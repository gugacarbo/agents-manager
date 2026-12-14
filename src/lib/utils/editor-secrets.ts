import { StateEffect, StateField } from "@codemirror/state";
import { Decoration, EditorView, WidgetType } from "@codemirror/view";

export type SecretSpan = { startByte: number; endByte: number; kind: string };

const SENSITIVE_KEYS = [
	"token",
	"secret",
	"password",
	"passwd",
	"api_key",
	"api-key",
	"apikey",
	"authorization",
	"credential",
	"cookie",
	"session",
	"dsn",
	"private_key",
	"access_key",
];

function byteOffset(encoder: TextEncoder, content: string, index: number) {
	return encoder.encode(content.slice(0, index)).length;
}

/**
 * Local mirror of the Rust secret detector (`crates/core/src/config.rs`):
 * quoted or bare values under sensitive keys, plus every value inside
 * `env`/`headers` objects or `[*.env]`/`[*.headers]` sections.
 * Re-run on the live draft so secrets typed during editing are masked
 * immediately, not only those present when the file was loaded.
 */
export function detectSecretSpans(content: string): SecretSpan[] {
	const encoder = new TextEncoder();
	const ranges: Array<[number, number]> = [];
	const objects = /["']?(?:env|headers)["']?\s*[:=]\s*\{([^{}]*)\}/dgi;
	for (const m of content.matchAll(objects)) {
		const innerRange = m.indices?.[1];
		if (innerRange) {
			ranges.push([innerRange[0], innerRange[1]]);
		}
	}
	const sections = /^\s*\[(?:[^\]\r\n]*[.])?(?:env|headers)\]\s*$/gim;
	const anySection = /^\s*\[[^\]\r\n]+\]\s*$/gm;
	for (const m of content.matchAll(sections)) {
		const start = m.index + m[0].length;
		anySection.lastIndex = start;
		const next = anySection.exec(content);
		ranges.push([start, next ? next.index : content.length]);
	}
	const assignments =
		/["']?([a-z0-9_.-]+)["']?\s*[:=]\s*(?:"((?:\\.|[^"\\\r\n])*)"|'([^'\r\n]*)'|([^\s#"'[{,\]]+))/dgi;
	const spans: SecretSpan[] = [];
	for (const m of content.matchAll(assignments)) {
		const key = (m[1] ?? "").toLowerCase();
		const value = m[2] ?? m[3] ?? m[4] ?? "";
		// Capture indices (`d` flag): `indexOf(value)` would find the key
		// itself when value === key (e.g. password="password") and mask
		// the key instead of the secret.
		const valueGroup = m[2] !== undefined ? 2 : m[3] !== undefined ? 3 : 4;
		const indices = m.indices?.[valueGroup];
		const start = indices ? indices[0] : m.index;
		const end = indices ? indices[1] : start + value.length;
		const sensitive =
			SENSITIVE_KEYS.some((needle) => key.includes(needle)) ||
			ranges.some(([s, e]) => start >= s && end <= e);
		if (
			!sensitive ||
			value.length === 0 ||
			(value.startsWith("${") && value.endsWith("}"))
		) {
			continue;
		}
		spans.push({
			startByte: byteOffset(encoder, content, start),
			endByte: byteOffset(encoder, content, end),
			kind: key,
		});
	}
	return spans;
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
	const encoder = new TextEncoder();
	const decoder = new TextDecoder();
	const bytes = encoder.encode(content);
	const clampByte = (offset: number) =>
		Math.min(Math.max(0, Math.trunc(offset) || 0), bytes.length);
	const intervals: Array<[number, number]> = spans.flatMap(
		({ startByte, endByte }) => {
			const from = decoder.decode(bytes.slice(0, clampByte(startByte))).length;
			const to = decoder.decode(bytes.slice(0, clampByte(endByte))).length;
			return from < to && to <= content.length
				? [[from, to] as [number, number]]
				: [];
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

export const setSecretsVisible = StateEffect.define<boolean>();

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

export function secretField(
	content: string,
	spans: SecretSpan[],
	visible: boolean,
) {
	return StateField.define<SecretState>({
		create: () => ({
			ranges: secretDecorations(content, spans),
			visible: visible,
		}),
		update: (state, transaction) => {
			const mapped = state.ranges.map(transaction.changes);
			// Re-detect on every change so newly typed secrets are masked too.
			const detected = secretDecorations(
				transaction.state.doc.toString(),
				detectSecretSpans(transaction.state.doc.toString()),
			);
			return {
				ranges: transaction.docChanged
					? mergeRanges(mapped, detected, transaction.state.doc.length)
					: mapped,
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
