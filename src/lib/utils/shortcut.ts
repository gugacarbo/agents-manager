// cspell:ignore Backquote spacebar arrowup arrowdown arrowleft arrowright pageup pagedown bracketleft bracketright backquote
import { i18n } from "@/lib/i18n";

const MODIFIER_ONLY_KEYS = new Set([
	"Control",
	"Alt",
	"AltGraph",
	"Shift",
	"Meta",
	"Super",
	"Hyper",
	"OS",
]);

const CODE_KEY_MAP: Record<string, string> = {
	Space: "Space",
	Tab: "Tab",
	ArrowUp: "Up",
	ArrowDown: "Down",
	ArrowLeft: "Left",
	ArrowRight: "Right",
	Home: "Home",
	End: "End",
	PageUp: "PageUp",
	PageDown: "PageDown",
	Insert: "Insert",
	Delete: "Delete",
	Minus: "Minus",
	Equal: "Equal",
	BracketLeft: "BracketLeft",
	BracketRight: "BracketRight",
	Backslash: "Backslash",
	Semicolon: "Semicolon",
	Quote: "Quote",
	Comma: "Comma",
	Period: "Period",
	Slash: "Slash",
	Backquote: "Backquote",
};

const KEY_NAME_MAP: Record<string, string> = {
	" ": "Space",
	space: "Space",
	spacebar: "Space",
	tab: "Tab",
	arrowup: "Up",
	up: "Up",
	arrowdown: "Down",
	down: "Down",
	arrowleft: "Left",
	left: "Left",
	arrowright: "Right",
	right: "Right",
	home: "Home",
	end: "End",
	pageup: "PageUp",
	pagedown: "PageDown",
	insert: "Insert",
	delete: "Delete",
	"-": "Minus",
	minus: "Minus",
	"=": "Equal",
	equal: "Equal",
	"[": "BracketLeft",
	bracketleft: "BracketLeft",
	"]": "BracketRight",
	bracketright: "BracketRight",
	"\\": "Backslash",
	backslash: "Backslash",
	";": "Semicolon",
	semicolon: "Semicolon",
	"'": "Quote",
	quote: "Quote",
	",": "Comma",
	comma: "Comma",
	".": "Period",
	period: "Period",
	"/": "Slash",
	slash: "Slash",
	"`": "Backquote",
	backquote: "Backquote",
};

const FUNCTION_KEY_RE = /^F([1-9]|1[0-2])$/;

export type ShortcutCaptureResult = { shortcut: string } | { error: string };

interface KeyLikeEvent {
	key: string;
	code?: string;
	ctrlKey: boolean;
	altKey: boolean;
	shiftKey: boolean;
	metaKey: boolean;
}

function resolveCanonicalKey(event: KeyLikeEvent): string | null {
	const code = event.code ?? "";
	if (/^Key[A-Z]$/.test(code)) {
		return code.slice(3);
	}
	if (/^Digit[0-9]$/.test(code)) {
		return code.slice(5);
	}
	if (FUNCTION_KEY_RE.test(code)) {
		return code;
	}
	if (Object.hasOwn(CODE_KEY_MAP, code)) {
		return CODE_KEY_MAP[code] ?? null;
	}

	const key = event.key;
	if (/^[a-zA-Z]$/.test(key)) {
		return key.toUpperCase();
	}
	if (/^[0-9]$/.test(key)) {
		return key;
	}
	const upperKey = key.toUpperCase();
	if (FUNCTION_KEY_RE.test(upperKey)) {
		return upperKey;
	}
	const lowerKey = key.toLowerCase();
	if (Object.hasOwn(KEY_NAME_MAP, lowerKey)) {
		return KEY_NAME_MAP[lowerKey] ?? null;
	}

	return null;
}

/** Captures and normalizes a keyboard shortcut from a `keydown` event. */
export function captureShortcutFromKeyEvent(
	event: KeyLikeEvent,
): ShortcutCaptureResult | null {
	if (MODIFIER_ONLY_KEYS.has(event.key)) {
		return null;
	}

	const modifiers: string[] = [];
	if (event.ctrlKey) modifiers.push("Ctrl");
	if (event.altKey) modifiers.push("Alt");
	if (event.shiftKey) modifiers.push("Shift");
	if (event.metaKey) modifiers.push("Super");

	if (
		event.key === "Escape" ||
		event.key === "Enter" ||
		event.key === "Backspace"
	) {
		return {
			error: i18n.t("shell.shortcuterrorkey", { key: event.key }),
		};
	}

	const primaryKey = resolveCanonicalKey(event);
	if (!primaryKey) {
		return { error: i18n.t("shell.shortcuterrorunsupported") };
	}

	if (primaryKey === "Tab") {
		return {
			error: i18n.t("shell.shortcuterrortab"),
		};
	}
	if (primaryKey === "F5" || primaryKey === "F12") {
		return {
			error: i18n.t("shell.shortcuterrorkeyreserved", { key: primaryKey }),
		};
	}

	if (modifiers.length === 0 && !FUNCTION_KEY_RE.test(primaryKey)) {
		return {
			error: i18n.t("shell.shortcuterrormodifier"),
		};
	}

	return { shortcut: [...modifiers, primaryKey].join("+") };
}

const MODIFIER_ORDER = ["Ctrl", "Alt", "Shift", "Super"] as const;

/**
 * Normalizes a shortcut from either dialect (`Mod+K` app hotkeys vs.
 * `Super+K` tray shortcuts, any modifier order/casing) into one canonical
 * string so cross-conflicts between the two systems can be detected.
 */
export function canonicalizeShortcut(
	shortcut: string | null | undefined,
): string | null {
	if (!shortcut || typeof shortcut !== "string") return null;
	const rawParts = shortcut
		.split("+")
		.map((part) => part.trim())
		.filter(Boolean);
	if (rawParts.length === 0) return null;
	const modifiers = new Set<string>();
	let primary: string | null = null;
	for (const part of rawParts) {
		const lower = part.toLowerCase();
		if (lower === "ctrl" || lower === "control") modifiers.add("Ctrl");
		else if (lower === "alt") modifiers.add("Alt");
		else if (lower === "shift") modifiers.add("Shift");
		else if (
			lower === "mod" ||
			lower === "super" ||
			lower === "meta" ||
			lower === "cmd" ||
			lower === "command" ||
			lower === "win"
		)
			modifiers.add("Super");
		else if (primary === null)
			primary =
				part.length === 1
					? part.toUpperCase()
					: part[0]?.toUpperCase() + part.slice(1);
		else return null;
	}
	if (!primary) return null;
	const ordered = MODIFIER_ORDER.filter((modifier) => modifiers.has(modifier));
	return [...ordered, primary].join("+");
}

/** Whether two shortcuts (either dialect) denote the same key combination. */
export function shortcutsConflict(
	a: string | null | undefined,
	b: string | null | undefined,
): boolean {
	const left = canonicalizeShortcut(a);
	return left !== null && left === canonicalizeShortcut(b);
}

interface EventTargetLike {
	closest?: (selector: string) => unknown;
	isContentEditable?: boolean;
	tagName?: string;
}

/**
 * Whether a keydown should be left to the focused element instead of being
 * interpreted as the global tray shortcut: editable fields (where e.g.
 * Ctrl+Shift+T belongs to the editor) and open dialogs.
 */
export function shouldIgnoreTrayShortcut(
	target: EventTargetLike | null | undefined,
): boolean {
	const element = target;
	if (element?.closest?.('[data-shortcut-recorder="true"]')) return true;
	if (
		typeof document !== "undefined" &&
		document.querySelector('[role="dialog"]')
	) {
		return true;
	}
	if (!element) return false;
	if (element.isContentEditable) return true;
	const tag = element.tagName?.toUpperCase();
	if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
	if (element.closest?.('input, textarea, select, [contenteditable="true"]'))
		return true;
	return false;
}

/** Splits a canonical shortcut string (e.g. `Ctrl+Shift+A`) into key labels. */
export function formatShortcutParts(shortcut: string): string[] {
	return shortcut
		.split("+")
		.map((part) => part.trim())
		.filter(Boolean);
}

/** Checks whether a `keydown` event matches a canonical shortcut string. */
export function matchesShortcut(
	event: KeyLikeEvent,
	shortcut: string | null | undefined,
): boolean {
	if (!shortcut) return false;
	const captured = captureShortcutFromKeyEvent(event);
	if (!captured || "error" in captured) return false;
	return captured.shortcut === shortcut;
}
