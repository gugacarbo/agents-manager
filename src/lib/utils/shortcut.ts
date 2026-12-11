// cspell:ignore Backquote spacebar arrowup arrowdown arrowleft arrowright pageup pagedown bracketleft bracketright backquote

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
		return { error: `${event.key} cannot be used in a global tray shortcut.` };
	}

	const primaryKey = resolveCanonicalKey(event);
	if (!primaryKey) {
		return { error: "Unsupported key. Try a letter, number, or function key." };
	}

	if (modifiers.length === 0 && !FUNCTION_KEY_RE.test(primaryKey)) {
		return {
			error: "Include a modifier key like Ctrl, Alt, Shift, or Super.",
		};
	}

	return { shortcut: [...modifiers, primaryKey].join("+") };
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
