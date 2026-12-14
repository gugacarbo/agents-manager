import { z } from "zod";
import { type AppPreferences_Deserialize, commands } from "@/bindings/tauri";
import { isTauriRuntime } from "./agents";
import { formatCoreError } from "./ipc-errors";

const appPreferencesSchema = z.object({
	minimizeToTray: z.boolean().default(true),
	trayShortcut: z.string().nullable().default(null),
	launchOnStartup: z.boolean().default(true),
	quotaRefreshIntervalMins: z.number().int().nullable().default(3),
	// Linked to the Deserialize shape. Rust now serializes `null` explicitly
	// ("off" survives a restart); `default(3)` only covers legacy payloads
	// where the field is absent.
}) satisfies z.ZodType<AppPreferences_Deserialize>;

export type AppPreferences = z.infer<typeof appPreferencesSchema>;

export const appPreferencesQueryKey = ["app-preferences"] as const;

export async function getAppPreferences(): Promise<AppPreferences> {
	if (!isTauriRuntime()) {
		return {
			minimizeToTray: true,
			trayShortcut: null,
			launchOnStartup: true,
			quotaRefreshIntervalMins: 3,
		};
	}

	try {
		const raw = await commands.getAppPreferences();
		return appPreferencesSchema.parse(raw);
	} catch (err) {
		throw formatCoreError(err);
	}
}

/**
 * Preference writes are serialized on a single chain: a get+set pair (quota
 * interval) or a full-object set (desktop toggles) must never interleave, or
 * the later write resurrects a stale snapshot and silently drops the other
 * change. `updateAppPreferences` performs its read inside the chain, so it
 * always merges onto the freshest persisted preferences.
 */
let preferenceWriteChain: Promise<unknown> = Promise.resolve();

function enqueuePreferenceWrite<T>(task: () => Promise<T>): Promise<T> {
	const run = preferenceWriteChain.then(task, task);
	preferenceWriteChain = run.then(
		() => undefined,
		() => undefined,
	);
	return run;
}

async function setAppPreferencesDirect(
	preferences: AppPreferences,
): Promise<AppPreferences> {
	if (!isTauriRuntime()) {
		return appPreferencesSchema.parse(preferences);
	}

	try {
		const raw = await commands.setAppPreferences(preferences);
		return appPreferencesSchema.parse(raw);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export function setAppPreferences(
	preferences: AppPreferences,
): Promise<AppPreferences> {
	return enqueuePreferenceWrite(() => setAppPreferencesDirect(preferences));
}

/** Reads the freshest preferences, applies `mutate`, and writes back -- atomically w.r.t. other preference writes. */
export function updateAppPreferences(
	mutate: (current: AppPreferences) => AppPreferences,
): Promise<AppPreferences> {
	return enqueuePreferenceWrite(async () => {
		const current = await getAppPreferences();
		return setAppPreferencesDirect(mutate(current));
	});
}
