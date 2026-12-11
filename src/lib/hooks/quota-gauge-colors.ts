import { useSyncExternalStore } from "react";
import { isTauriRuntime } from "@/lib/ipc/agents";

const key = "agents-manager-quota-gauge-colors";
const eventName = "quota-gauge-colors-change";

export type GaugeProviderId =
	| "claude"
	| "codex"
	| "platon"
	| "meta"
	| "openrouter";

export interface ProviderGaugeColors {
	normal: string;
	warning: string;
	critical: string;
	offline: string;
}

export type QuotaGaugeColors = Record<GaugeProviderId, ProviderGaugeColors>;

export type GaugeTone = keyof ProviderGaugeColors;

export const GAUGE_TONES: readonly GaugeTone[] = [
	"normal",
	"warning",
	"critical",
	"offline",
];

/**
 * Defaults mirror the current semantic gauge tones (dark theme anchors in
 * src/index.css): success-green ring, gold fill, orange warning, red critical.
 */
export const DEFAULT_GAUGE_COLORS: QuotaGaugeColors = {
	claude: {
		normal: "#acdab5",
		warning: "#f97316",
		critical: "#ef4444",
		offline: "#eac17b",
	},
	codex: {
		normal: "#acdab5",
		warning: "#f97316",
		critical: "#ef4444",
		offline: "#eac17b",
	},
	platon: {
		normal: "#acdab5",
		warning: "#f97316",
		critical: "#ef4444",
		offline: "#eac17b",
	},
	meta: {
		normal: "#acdab5",
		warning: "#f97316",
		critical: "#ef4444",
		offline: "#eac17b",
	},
	openrouter: {
		normal: "#acdab5",
		warning: "#f97316",
		critical: "#ef4444",
		offline: "#eac17b",
	},
};

const HEX_COLOR_RE = /^#[0-9a-fA-F]{6}$/;

export function normalizeHexColor(value: unknown, fallback: string): string {
	return typeof value === "string" && HEX_COLOR_RE.test(value)
		? value.toLowerCase()
		: fallback;
}

function cloneColors(colors: QuotaGaugeColors): QuotaGaugeColors {
	return {
		claude: { ...colors.claude },
		codex: { ...colors.codex },
		platon: { ...colors.platon },
		meta: { ...colors.meta },
		openrouter: { ...colors.openrouter },
	};
}

function normalizeProviderColors(
	value: unknown,
	fallback: ProviderGaugeColors,
): ProviderGaugeColors {
	const source =
		value !== null && typeof value === "object"
			? (value as Partial<Record<GaugeTone, unknown>>)
			: {};
	return {
		normal: normalizeHexColor(source.normal, fallback.normal),
		warning: normalizeHexColor(source.warning, fallback.warning),
		critical: normalizeHexColor(source.critical, fallback.critical),
		offline: normalizeHexColor(source.offline, fallback.offline),
	};
}

export function parseQuotaGaugeColors(value: string | null): QuotaGaugeColors {
	if (value === null) return cloneColors(DEFAULT_GAUGE_COLORS);
	try {
		const parsed: unknown = JSON.parse(value);
		const source =
			parsed !== null && typeof parsed === "object"
				? (parsed as Partial<Record<GaugeProviderId, unknown>>)
				: {};
		return {
			claude: normalizeProviderColors(
				source.claude,
				DEFAULT_GAUGE_COLORS.claude,
			),
			codex: normalizeProviderColors(source.codex, DEFAULT_GAUGE_COLORS.codex),
			platon: normalizeProviderColors(
				source.platon,
				DEFAULT_GAUGE_COLORS.platon,
			),
			meta: normalizeProviderColors(source.meta, DEFAULT_GAUGE_COLORS.meta),
			openrouter: normalizeProviderColors(
				source.openrouter,
				DEFAULT_GAUGE_COLORS.openrouter,
			),
		};
	} catch {
		return cloneColors(DEFAULT_GAUGE_COLORS);
	}
}

let cacheRaw: string | null | undefined;
let cacheValue: QuotaGaugeColors = DEFAULT_GAUGE_COLORS;

/** Returns the current full palette (defaults filled in) without subscribing. */
export function getQuotaGaugeColors(): QuotaGaugeColors {
	return readQuotaGaugeColors();
}

function readQuotaGaugeColors(): QuotaGaugeColors {
	let raw: string | null;
	try {
		raw = localStorage.getItem(key);
	} catch {
		raw = null;
	}
	if (raw !== cacheRaw) {
		cacheRaw = raw;
		cacheValue = parseQuotaGaugeColors(raw);
	}
	return cacheValue;
}

/** Returns the override palette for one provider, or undefined when it matches the defaults (use theme tokens). */
export function getCustomGaugeColors(
	provider: GaugeProviderId,
	source?: QuotaGaugeColors,
): ProviderGaugeColors | undefined {
	const colors = (source ?? readQuotaGaugeColors())[provider];
	const defaults = DEFAULT_GAUGE_COLORS[provider];
	const isDefault =
		colors.normal === defaults.normal &&
		colors.warning === defaults.warning &&
		colors.critical === defaults.critical &&
		colors.offline === defaults.offline;
	return isDefault ? undefined : colors;
}

/** Returns the full per-provider gauge palette, with per-field defaults filled in. */
export function useQuotaGaugeColors(): QuotaGaugeColors {
	return useSyncExternalStore(
		subscribe,
		readQuotaGaugeColors,
		() => DEFAULT_GAUGE_COLORS,
	);
}

function subscribe(callback: () => void) {
	window.addEventListener(eventName, callback);
	window.addEventListener("storage", callback);
	return () => {
		window.removeEventListener(eventName, callback);
		window.removeEventListener("storage", callback);
	};
}

function persist(colors: QuotaGaugeColors) {
	try {
		localStorage.setItem(key, JSON.stringify(colors));
	} catch {
		/* Storage unavailable (private mode, quota) — keep in-memory state only. */
	}
	window.dispatchEvent(new Event(eventName));
}

/** Persists one provider's gauge colors (invalid hex falls back to that provider's defaults). */
export function setProviderGaugeColors(
	provider: GaugeProviderId,
	colors: Partial<ProviderGaugeColors>,
): void {
	const current = readQuotaGaugeColors();
	const next = cloneColors(current);
	next[provider] = normalizeProviderColors(
		colors,
		DEFAULT_GAUGE_COLORS[provider],
	);
	persist(next);
	void syncTrayGaugeColors(next)?.catch(() => {
		/* Ignore IPC sync failures in non-desktop or test environments. */
	});
}

/** Restores one provider to its default gauge colors. */
export function resetProviderGaugeColors(provider: GaugeProviderId): void {
	const current = readQuotaGaugeColors();
	const next = cloneColors(current);
	next[provider] = { ...DEFAULT_GAUGE_COLORS[provider] };
	persist(next);
	void syncTrayGaugeColors(next)?.catch(() => {
		/* Ignore IPC sync failures in non-desktop or test environments. */
	});
}

let traySync: ((colors: QuotaGaugeColors) => Promise<void>) | null = null;

function syncTrayGaugeColors(colors: QuotaGaugeColors): Promise<void> | null {
	if (!isTauriRuntime()) return null;
	if (!traySync) return null;
	return traySync(colors);
}

/** Registers the tray IPC sync used after every palette change (set once at boot). */
export function registerTrayGaugeColorSync(
	sync: (colors: QuotaGaugeColors) => Promise<void>,
): void {
	traySync = sync;
}
