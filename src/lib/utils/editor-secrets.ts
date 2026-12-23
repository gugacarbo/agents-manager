import { StateEffect, StateField } from "@codemirror/state";
import { Decoration, EditorView, WidgetType } from "@codemirror/view";
import { findSecrets } from "./secret-detect";

export type SecretSpan = { startByte: number; endByte: number; kind: string };

function utf8Length(code: number) {
	if (code < 0x80) return 1;
	if (code < 0x800) return 2;
	return code < 0x10000 ? 3 : 4;
}

/**
 * Converts ascending offsets between string indices and UTF-8 bytes in a
 * single pass over the content.
 */
function convertOffsets(
	content: string,
	offsets: number[],
	from: "index" | "byte",
) {
	const result = new Map<number, number>();
	let index = 0;
	let byte = 0;
	for (const offset of [...offsets].sort((a, b) => a - b)) {
		while (
			index < content.length &&
			(from === "index" ? index : byte) < offset
		) {
			const code = content.codePointAt(index) as number;
			index += code > 0xffff ? 2 : 1;
			byte += utf8Length(code);
		}
		result.set(offset, from === "index" ? byte : index);
	}
	return result;
}

/**
 * Local counterpart of the Rust secret detector. Re-run on the live draft so
 * secrets typed during editing are masked immediately, not only those present
 * when the file was loaded.
 */
export function detectSecretSpans(content: string): SecretSpan[] {
	const ranges = findSecrets(content);
	const bytes = convertOffsets(
		content,
		ranges.flatMap(({ start, end }) => [start, end]),
		"index",
	);
	return ranges.map(({ start, end, kind }) => ({
		startByte: bytes.get(start) as number,
		endByte: bytes.get(end) as number,
		kind,
	}));
}

class SecretWidget extends WidgetType {
	toDOM() {
		const span = document.createElement("span");
		span.textContent = "••••••";
		span.setAttribute("aria-label", "Hidden secret");
		return span;
	}
}

/**
 * Normalizes caller-supplied spans into sorted, non-overlapping ranges:
 * byte offsets are clamped to the content, empty/out-of-range spans are
 * dropped, and overlapping or adjacent spans are merged. Tolerating
 * unsorted/overlapping spans here keeps every consumer (editor
 * decorations and text redaction alike) from emitting malformed output.
 */
export function normalizeSecretSpans(
	content: string,
	spans: SecretSpan[],
): Array<[number, number]> {
	const clamp = (offset: number) => Math.max(0, Math.trunc(offset) || 0);
	const index = convertOffsets(
		content,
		spans.flatMap(({ startByte, endByte }) => [
			clamp(startByte),
			clamp(endByte),
		]),
		"byte",
	);
	const intervals: Array<[number, number]> = spans.flatMap(
		({ startByte, endByte }) => {
			const from = index.get(clamp(startByte)) as number;
			const to = index.get(clamp(endByte)) as number;
			return from < to ? [[from, to] as [number, number]] : [];
		},
	);
	intervals.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
	const merged: Array<[number, number]> = [];
	for (const [from, to] of intervals) {
		const last = merged.at(-1);
		if (last && from <= last[1]) last[1] = Math.max(last[1], to);
		else merged.push([from, to]);
	}
	return merged;
}

export function secretDecorations(content: string, spans: SecretSpan[]) {
	return Decoration.set(
		normalizeSecretSpans(content, spans).map(([from, to]) =>
			Decoration.replace({ widget: new SecretWidget() }).range(from, to),
		),
		true,
	);
}

export function redactSecrets(
	content: string,
	ranges: ReturnType<typeof secretDecorations>,
) {
	const parts: string[] = [];
	let cursor = 0;
	ranges.between(0, content.length, (from, to) => {
		// Tolerate unsorted/overlapping ranges: never slice backwards or
		// emit the same span twice — a range ending at/before the cursor
		// (empty or fully overlapped) is skipped entirely, no mask.
		const end = Math.min(to, content.length);
		if (end <= cursor) return;
		const start = Math.max(cursor, Math.min(from, content.length));
		parts.push(content.slice(cursor, start), "••••••");
		cursor = end;
	});
	parts.push(content.slice(cursor));
	return parts.join("");
}

export function maskedConfig(content: string, spans: SecretSpan[]) {
	return redactSecrets(content, secretDecorations(content, spans));
}

/** Masks what the caller already knows about plus what is detected now. */
export function maskContent(content: string, spans: SecretSpan[] = []) {
	return maskedConfig(content, [...spans, ...detectSecretSpans(content)]);
}

export const setSecretsVisible = StateEffect.define<boolean>();
export const setSecretSpans = StateEffect.define<SecretSpan[]>();

type SecretState = {
	ranges: ReturnType<typeof secretDecorations>;
	visible: boolean;
};

function mergeRanges(
	a: SecretState["ranges"],
	b: SecretState["ranges"],
	length: number,
) {
	const intervals: Array<[number, number]> = [];
	const collect = (set: SecretState["ranges"]) =>
		set.between(0, length, (from, to) => {
			intervals.push([from, to]);
		});
	collect(a);
	collect(b);
	intervals.sort((x, y) => x[0] - y[0]);
	const merged: Array<[number, number]> = [];
	for (const [from, to] of intervals) {
		const last = merged.at(-1);
		if (last && from <= last[1]) last[1] = Math.max(last[1], to);
		else merged.push([from, to]);
	}
	return Decoration.set(
		merged.map(([from, to]) =>
			Decoration.replace({ widget: new SecretWidget() }).range(from, to),
		),
		true,
	);
}

function detectedRanges(content: string, spans: SecretSpan[] = []) {
	return secretDecorations(content, [...spans, ...detectSecretSpans(content)]);
}

export function secretField(
	content: string,
	spans: SecretSpan[],
	visible: boolean,
) {
	return StateField.define<SecretState>({
		create: () => ({
			ranges: detectedRanges(content, spans),
			visible: visible,
		}),
		update: (state, transaction) => {
			let ranges = state.ranges;
			const reset = transaction.effects.find((effect) =>
				effect.is(setSecretSpans),
			);
			if (reset) {
				ranges = detectedRanges(transaction.state.doc.toString(), reset.value);
			} else if (transaction.docChanged) {
				// Re-detect on every change so newly typed secrets are masked too.
				ranges = mergeRanges(
					ranges.map(transaction.changes),
					detectedRanges(transaction.state.doc.toString()),
					transaction.state.doc.length,
				);
			}
			return {
				ranges,
				visible: transaction.effects.reduce(
					(current, effect) =>
						effect.is(setSecretsVisible) ? effect.value : current,
					state.visible,
				),
			};
		},
		provide: (field) =>
			EditorView.decorations.from(field, (state) =>
				state.visible ? Decoration.none : state.ranges,
			),
	});
}
