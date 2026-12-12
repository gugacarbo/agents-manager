import { useSyncExternalStore } from "react";
import { isTauriRuntime } from "@/lib/ipc/agents";
import type { GaugeProviderId } from "./quota-gauge-colors";

const key = "agents-manager-quota-weekly-bottleneck";
const eventName = "quota-weekly-bottleneck-change";

/** Providers with a 5h + 7d window pair that can show the weekly bottleneck. */
export type WeeklyBottleneckProviderId = Extract<
	GaugeProviderId,
	"claude" | "codex" | "meta"
>;

export const WEEKLY_BOTTLENECK_PROVIDERS: readonly WeeklyBottleneckProviderId[] =
	["claude", "codex", "meta"];

/** Enabled when the user has not customized the preference (legacy behavior). */
export const DEFAULT_WEEKLY_BOTTLENECK_PROVIDERS: readonly WeeklyBottleneckProviderId[] =
	["claude", "codex", "meta"];

export type WeeklyBottleneckProviders = Record<
	WeeklyBottleneckProviderId,
	boolean
>;

export function parseWeeklyBottleneckProviders(
	value: string | null,
): WeeklyBottleneckProviders {
	const fallback: WeeklyBottleneckProviders = {
		claude: true,
		codex: true,
		meta: true,
	};
	if (value === null) return fallback;
	try {
		const parsed: unknown = JSON.parse(value);
		const source =
			parsed !== null && typeof parsed === "object"
				? (parsed as Partial<Record<WeeklyBottleneckProviderId, unknown>>)
				: {};
		return {
			claude:
				typeof source.claude === "boolean" ? source.claude : fallback.claude,
			codex: typeof source.codex === "boolean" ? source.codex : fallback.codex,
			meta: typeof source.meta === "boolean" ? source.meta : fallback.meta,
		};
	} catch {
		return fallback;
	}
}

let cacheRaw: string | null | undefined;
let cacheValue: WeeklyBottleneckProviders = {
	claude: true,
	codex: true,
	meta: true,
};

/** Returns the current weekly-bottleneck preference map without subscribing. */
export function getWeeklyBottleneckProviders(): WeeklyBottleneckProviders {
	return readWeeklyBottleneckProviders();
}

function readWeeklyBottleneckProviders(): WeeklyBottleneckProviders {
	let raw: string | null;
	try {
		raw = localStorage.getItem(key);
	} catch {
		raw = null;
	}
	if (raw !== cacheRaw) {
		cacheRaw = raw;
		cacheValue = parseWeeklyBottleneckProviders(raw);
	}
	return cacheValue;
}

/** Enabled provider ids, in canonical order, for the Rust tray sync. */
export function enabledWeeklyBottleneckProviders(
	source?: WeeklyBottleneckProviders,
): WeeklyBottleneckProviderId[] {
	const providers = source ?? readWeeklyBottleneckProviders();
	return WEEKLY_BOTTLENECK_PROVIDERS.filter((id) => providers[id]);
}

/** Whether weekly-bottleneck mode is enabled for one provider. */
export function useWeeklyBottleneckEnabled(
	provider: WeeklyBottleneckProviderId,
): boolean {
	return useWeeklyBottleneckProviders()[provider];
}

/** Returns the full weekly-bottleneck preference map. */
export function useWeeklyBottleneckProviders(): WeeklyBottleneckProviders {
	return useSyncExternalStore(subscribe, readWeeklyBottleneckProviders, () => ({
		claude: true,
		codex: true,
		meta: true,
	}));
}

function subscribe(callback: () => void) {
	window.addEventListener(eventName, callback);
	window.addEventListener("storage", callback);
	return () => {
		window.removeEventListener(eventName, callback);
		window.removeEventListener("storage", callback);
	};
}

function persist(providers: WeeklyBottleneckProviders) {
	try {
		localStorage.setItem(key, JSON.stringify(providers));
	} catch {
		/* Storage unavailable (private mode, quota) — keep in-memory state only. */
	}
	window.dispatchEvent(new Event(eventName));
}

/** Persists one provider's weekly-bottleneck preference and syncs the Rust tray. */
export function setProviderWeeklyBottleneck(
	provider: WeeklyBottleneckProviderId,
	enabled: boolean,
): void {
	const next = {
		...readWeeklyBottleneckProviders(),
		[provider]: enabled,
	};
	persist(next);
	void syncTrayWeeklyBottleneck(next)?.catch(() => {
		/* Ignore IPC sync failures in non-desktop or test environments. */
	});
}

let traySync:
	| ((providers: WeeklyBottleneckProviderId[]) => Promise<void>)
	| null = null;

function syncTrayWeeklyBottleneck(
	providers: WeeklyBottleneckProviders,
): Promise<void> | null {
	if (!isTauriRuntime()) return null;
	if (!traySync) return null;
	return traySync(enabledWeeklyBottleneckProviders(providers));
}

/** Registers the tray IPC sync used after every preference change (set once at boot). */
export function registerTrayWeeklyBottleneckSync(
	sync: (providers: WeeklyBottleneckProviderId[]) => Promise<void>,
): void {
	traySync = sync;
}
