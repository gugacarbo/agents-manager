import type { SecretSpan } from "./editor-secrets";

/** CodeMirror keeps documents with `\n` only. */
export function toDocumentText(value: string) {
	return value.replace(/\r\n?/g, "\n");
}

/** Byte spans of a CRLF file, moved onto the `\n` document. */
export function toDocumentSpans(value: string, spans: SecretSpan[]) {
	if (!value.includes("\r\n")) return spans;
	const bytes = new TextEncoder().encode(value);
	const removed = new Uint32Array(bytes.length + 1);
	for (let i = 0; i < bytes.length; i++) {
		const pair = bytes[i] === 13 && bytes[i + 1] === 10;
		removed[i + 1] = (removed[i] as number) + (pair ? 1 : 0);
	}
	const move = (offset: number) => {
		const clamped = Math.min(Math.max(0, offset), bytes.length);
		return clamped - (removed[clamped] as number);
	};
	return spans.map((span) => ({
		...span,
		startByte: move(span.startByte),
		endByte: move(span.endByte),
	}));
}
