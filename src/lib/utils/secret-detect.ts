// cspell:ignore pousr baprs AKIA glpat
/**
 * Single-pass, error-tolerant scanner over JSON and TOML that finds literal
 * secrets together with their offsets. It never rejects a half-typed draft,
 * because drafts must stay masked while they are being edited. Markdown and
 * other prose fall back to a plain assignment pattern.
 */
export type SecretRange = { start: number; end: number; kind: string };

const NEEDLES =
	"token|secret|password|passwd|api_key|api-key|apikey|authorization|credential|cookie|session|dsn|private_key|access_key";
const SENSITIVE_KEY = new RegExp(NEEDLES, "i");
const SECRET_CONTAINERS = new Set(["env", "headers", "http_headers"]);
const SECRET_FLAG = new RegExp(`^--?[\\w-]*(?:${NEEDLES})[\\w-]*$`, "i");
const INLINE_ASSIGNMENT = new RegExp(
	`^(?:--?)?[\\w.-]*(?:${NEEDLES})[\\w.-]*=`,
	"i",
);
const INLINE_HEADER = new RegExp(
	`^\\s*[\\w-]*(?:${NEEDLES}|-key)[\\w-]*\\s*:\\s*`,
	"i",
);
const URL_PARAM = new RegExp(
	`^(?:${NEEDLES}|key|auth|sig|signature)$|${NEEDLES}`,
	"i",
);
const KNOWN_PREFIX =
	/(?<![\w-])(?:sk-[\w-]{16,}|gh[pousr]_\w{16,}|glpat-[\w-]{16,}|github_pat_\w{20,}|xox[baprs]-[\w-]{10,}|AKIA[0-9A-Z]{16}|AIza[\w-]{30,})/g;
// Inside a longer string, such as a shell command.
const EMBEDDED = [
	/\b(?:authorization|x-api-key)\s*:\s*((?:bearer |token |basic )?[^\s"'\\]{8,})["']/dgi,
	/--[a-z0-9-]*(?:token|secret|password|passwd|api[-_]?key|access[-_]?key|private[-_]?key)=([^\s"']+)/dgi,
];
const PREFIXED_VALUE =
	/^(?:sk-|gh[pousr]_|github_pat_|xox[baprs]-|AKIA)[\w-]{3,}$/;
const ENV_REFERENCE = /\$\{[A-Za-z_]\w*\}/g;
// The lookbehind keeps a long run of word characters linear.
const ASSIGNMENT =
	/["']?(?<![a-z0-9_.-])([a-z0-9_.-]+)["']?\s*[:=]\s*(?:"((?:\\.|[^"\\\r\n])*)"|'([^'\r\n]*)'|([^\s#"'[{,\]]+))/dgi;
const TABLE_HEADER =
	/\[\[?([^[\]{},=\r\n]*)\]\]?[ \t]*(?:#[^\r\n]*)?(?=\r?$)/my;

type Token = { text: string; start: number; end: number };
type Frame = {
	array: boolean;
	path: string[];
	words: Token[];
	key: string[] | null;
	previous: string;
};

function frame(array: boolean, path: string[]): Frame {
	return { array, path, words: [], key: null, previous: "" };
}

function keyParts(words: Token[], quoted: Set<Token>): string[] {
	return words.flatMap((word) =>
		quoted.has(word) ? [word.text] : word.text.split(".").filter(Boolean),
	);
}

/** Nothing left to leak once the references and auth scheme are removed. */
function onlyReferences(value: string) {
	if (!value.includes("${")) return false;
	return (
		value.replace(ENV_REFERENCE, "").replace(/bearer|basic|token|\s/gi, "") ===
		""
	);
}

function sensitiveKey(path: string[], value: string) {
	const key = (path.at(-1) ?? "").toLowerCase();
	const parents = path.slice(0, -1).map((part) => part.toLowerCase());
	// These name environment variables instead of holding their value.
	if (
		(key.endsWith("_env_var") ||
			key === "env_vars" ||
			parents.includes("env_http_headers")) &&
		/^[A-Z_][A-Z0-9_]*$/.test(value)
	) {
		return false;
	}
	if (parents.some((part) => SECRET_CONTAINERS.has(part))) return true;
	// Token counters such as `max_output_tokens` are not credentials.
	if (key.includes("tokens") && /^-?[\d.]+$/.test(value)) return false;
	return SENSITIVE_KEY.test(key);
}

function inspect(
	out: SecretRange[],
	token: Token,
	path: string[],
	previous: string,
) {
	const { text, start } = token;
	const kind = (path.at(-1) ?? "").toLowerCase();
	const add = (from: number, to: number) => {
		const value = text.slice(from, to);
		if (value && !onlyReferences(value)) {
			out.push({ start: start + from, end: start + to, kind });
		}
	};
	if (!text || /^(?:true|false|null)$/.test(text)) return;
	if (
		sensitiveKey(path, text) ||
		PREFIXED_VALUE.test(text) ||
		(SECRET_FLAG.test(previous) && !/^(?:-|\d+$)/.test(text))
	) {
		add(0, text.length);
		return;
	}
	const inline =
		INLINE_ASSIGNMENT.exec(text) ??
		(previous ? INLINE_HEADER.exec(text) : null);
	if (inline) add(inline[0].length, text.length);
	if (!text.includes("://")) return;
	for (const match of text.matchAll(/:\/\/[^/\s:@]*:([^/\s@]+)@/dg)) {
		const [from, to] = match.indices?.[1] ?? [0, 0];
		add(from, to);
	}
	for (const match of text.matchAll(/[?&]([^=&#\s]+)=([^&#\s]+)/dg)) {
		const [from, to] = match.indices?.[2] ?? [0, 0];
		if (URL_PARAM.test(match[1] ?? "")) add(from, to);
	}
}

function endOfQuoted(content: string, from: number, quote: string) {
	const triple = quote.repeat(3);
	if (content.startsWith(triple, from)) {
		const close = content.indexOf(triple, from + 3);
		return close < 0
			? { inner: from + 3, end: content.length, next: content.length }
			: { inner: from + 3, end: close, next: close + 3 };
	}
	let i = from + 1;
	while (i < content.length && content[i] !== "\n" && content[i] !== "\r") {
		if (content[i] === quote) return { inner: from + 1, end: i, next: i + 1 };
		i += quote === '"' && content[i] === "\\" ? 2 : 1;
	}
	const end = Math.min(i, content.length);
	return { inner: from + 1, end, next: end };
}

function scanStructured(content: string, json: boolean) {
	const out: SecretRange[] = [];
	const consumed: Array<[number, number]> = [];
	const quoted = new Set<Token>();
	let stack = [frame(false, [])];
	let lineStart = true;
	const top = () => stack[stack.length - 1] as Frame;
	const reset = (current: Frame) => {
		current.words = [];
		current.key = null;
	};
	const value = (token: Token) => {
		const current = top();
		if (current.array) {
			inspect(out, token, current.path, current.previous);
			consumed.push([token.start, token.end]);
			current.previous = token.text;
		} else if (current.key) {
			inspect(out, token, [...current.path, ...current.key], "");
			consumed.push([token.start, token.end]);
			reset(current);
		} else {
			current.words.push(token);
		}
	};
	const delimiters = json ? /[\s{}[\],:"']/ : /[\s{}[\],="'#]/;
	let i = 0;
	while (i < content.length) {
		const char = content[i] as string;
		if (char === "\n") {
			if (!json && !top().array) reset(top());
			lineStart = true;
			i++;
			continue;
		}
		if (/\s/.test(char)) {
			i++;
			continue;
		}
		if (json && (content.startsWith("//", i) || content.startsWith("/*", i))) {
			const line = content[i + 1] === "/";
			const close = content.indexOf(line ? "\n" : "*/", i + 2);
			i = close < 0 ? content.length : close + (line ? 0 : 2);
			continue;
		}
		if (!json && lineStart && char === "[") {
			TABLE_HEADER.lastIndex = i;
			const header = TABLE_HEADER.exec(content);
			if (header) {
				const path = (header[1] ?? "")
					.split(".")
					.map((part) => part.trim().replace(/^["']|["']$/g, ""));
				stack = [frame(false, path)];
				i += header[0].length;
				continue;
			}
		}
		lineStart = false;
		if (!json && char === "#") {
			const next = content.indexOf("\n", i);
			i = next < 0 ? content.length : next;
		} else if (char === '"' || char === "'") {
			const { inner, end, next } = endOfQuoted(content, i, char);
			const token = { text: content.slice(inner, end), start: inner, end };
			quoted.add(token);
			value(token);
			i = next;
		} else if (char === (json ? ":" : "=")) {
			const current = top();
			current.key = keyParts(current.words, quoted);
			current.words = [];
			i++;
		} else if (char === "{" || char === "[") {
			const current = top();
			const path = [...current.path, ...(current.key ?? [])];
			reset(current);
			stack.push(frame(char === "[", path));
			i++;
		} else if (char === "}" || char === "]") {
			if (stack.length > 1) stack.pop();
			reset(top());
			i++;
		} else if (char === ",") {
			reset(top());
			i++;
		} else {
			let end = i + 1;
			while (end < content.length && !delimiters.test(content[end] as string)) {
				end++;
			}
			value({ text: content.slice(i, end), start: i, end });
			i = end;
		}
	}
	return { out, consumed };
}

/** `key: value` and `key=value` in prose the structured scanner skipped. */
function scanProse(content: string, consumed: Array<[number, number]>) {
	const out: SecretRange[] = [];
	let cursor = 0;
	for (const match of content.matchAll(ASSIGNMENT)) {
		const group = match[2] !== undefined ? 2 : match[3] !== undefined ? 3 : 4;
		const [start, end] = match.indices?.[group] ?? [0, 0];
		while ((consumed[cursor]?.[1] ?? Infinity) <= start) cursor++;
		const taken = consumed[cursor];
		if (taken && taken[0] < end) continue;
		inspect(
			out,
			{ text: match[group] ?? "", start, end },
			[match[1] ?? ""],
			"",
		);
	}
	return out;
}

/** A leading `[table]` or `[[table]]` line is TOML, not a JSON array. */
function isJson(content: string) {
	const body = content.replace(/^(?:\s|\/\/[^\n]*|\/\*[\s\S]*?\*\/)+/, "");
	if (body.startsWith("{")) return true;
	TABLE_HEADER.lastIndex = 0;
	return /^\[\s*[{["\]]/.test(body) && !TABLE_HEADER.test(body);
}

export function findSecrets(content: string): SecretRange[] {
	const json = isJson(content);
	const { out, consumed } = scanStructured(content, json);
	if (!json) out.push(...scanProse(content, consumed));
	for (const match of content.matchAll(KNOWN_PREFIX)) {
		out.push({
			start: match.index,
			end: match.index + match[0].length,
			kind: "token",
		});
	}
	for (const pattern of EMBEDDED) {
		for (const match of content.matchAll(pattern)) {
			const [start, end] = match.indices?.[1] ?? [0, 0];
			if (!onlyReferences(content.slice(start, end))) {
				out.push({ start, end, kind: "token" });
			}
		}
	}
	out.sort((a, b) => a.start - b.start || b.end - a.end);
	// Drop ranges already covered by a previous one.
	let covered = 0;
	return out.filter((range) => {
		if (range.end <= covered) return false;
		covered = range.end;
		return true;
	});
}
