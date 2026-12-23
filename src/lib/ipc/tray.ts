import { listen } from "@tauri-apps/api/event";
import { z } from "zod";
import { commands, type TrayIconState_Serialize } from "@/bindings/tauri";
import { isTauriRuntime } from "./agents";
import { formatCoreError } from "./ipc-errors";

const trayIconStateSchema = z.object({
	primaryAccountKey: z.string().nullable(),
	effectivePrimaryAccountKey: z.string().nullable(),
	extrasExpanded: z.boolean(),
	canExpandExtras: z.boolean(),
	monitorIconsExpanded: z.boolean(),
	canExpandMonitorIcons: z.boolean(),
}) satisfies z.ZodType<TrayIconState_Serialize>;

export type TrayIconState = z.infer<typeof trayIconStateSchema>;

export const trayIconStateQueryKey = ["tray-icon-state"] as const;

const defaultTrayIconState: TrayIconState = {
	primaryAccountKey: null,
	effectivePrimaryAccountKey: null,
	extrasExpanded: false,
	canExpandExtras: false,
	monitorIconsExpanded: false,
	canExpandMonitorIcons: false,
};

export async function openMainWindow(): Promise<void> {
	if (!isTauriRuntime()) return;
	try {
		await commands.openMainWindow();
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function hideTrayMenu(): Promise<void> {
	if (!isTauriRuntime()) return;
	try {
		await commands.hideTrayMenu();
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function resizeTrayMenu(height: number): Promise<void> {
	if (!isTauriRuntime()) return;
	try {
		await commands.resizeTrayMenu(Math.round(height));
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function toggleTrayMenu(): Promise<void> {
	if (!isTauriRuntime()) return;
	try {
		await commands.toggleTrayMenu();
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function getTrayIconState(): Promise<TrayIconState> {
	if (!isTauriRuntime()) return defaultTrayIconState;
	try {
		return trayIconStateSchema.parse(await commands.getTrayIconState());
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function setPrimaryTrayAccount(
	accountKey: string | null,
): Promise<TrayIconState> {
	if (!isTauriRuntime()) {
		return {
			...defaultTrayIconState,
			primaryAccountKey: accountKey,
			effectivePrimaryAccountKey: accountKey,
		};
	}
	try {
		return trayIconStateSchema.parse(
			await commands.setPrimaryTrayAccount(accountKey),
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function syncTrayFavorites(
	favorites: string[],
): Promise<TrayIconState> {
	if (!isTauriRuntime()) return defaultTrayIconState;
	try {
		return trayIconStateSchema.parse(
			await commands.syncTrayFavorites(favorites),
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function syncTrayMonitorMetrics(
	metrics: string[],
): Promise<TrayIconState> {
	if (!isTauriRuntime()) return defaultTrayIconState;
	try {
		return trayIconStateSchema.parse(
			await commands.syncTrayMonitorMetrics(metrics),
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export interface TrayGaugePalette {
	normal: string;
	warning: string;
	critical: string;
	offline: string;
}

/** Syncs custom per-provider gauge palettes so native tray icons match in-app colors. */
export async function syncTrayGaugePalettes(
	palettes: Record<string, TrayGaugePalette>,
): Promise<void> {
	if (!isTauriRuntime()) return;
	try {
		await commands.syncTrayGaugePalettes(palettes);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export interface TrayGaugeThresholds {
	ringWarningPct: number;
	ringCriticalPct: number;
	fillWarningPct: number;
	fillCriticalPct: number;
}

/** Syncs the shared gauge thresholds so native tray icons match the tier settings. */
export async function syncTrayGaugeThresholds(
	thresholds: TrayGaugeThresholds,
): Promise<void> {
	if (!isTauriRuntime()) return;
	try {
		await commands.syncTrayGaugeThresholds(thresholds);
	} catch (err) {
		throw formatCoreError(err);
	}
}

/** Syncs the enabled per-provider weekly-bottleneck set so native tray icons match the preference. */
export async function syncTrayWeeklyBottleneckProviders(
	providers: string[],
): Promise<void> {
	if (!isTauriRuntime()) return;
	try {
		await commands.syncTrayWeeklyBottleneckProviders(providers);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function toggleExtraTrayIcons(): Promise<TrayIconState> {
	if (!isTauriRuntime()) return defaultTrayIconState;
	try {
		return trayIconStateSchema.parse(await commands.toggleExtraTrayIcons());
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function toggleMonitorTrayIcons(): Promise<TrayIconState> {
	if (!isTauriRuntime()) return defaultTrayIconState;
	try {
		return trayIconStateSchema.parse(await commands.toggleMonitorTrayIcons());
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function quitApp(): Promise<void> {
	if (!isTauriRuntime()) return;
	try {
		await commands.quitApp();
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function listenTrayPointerLeave(
	onLeave: () => void,
): Promise<() => void> {
	if (!isTauriRuntime()) return () => {};
	return listen("tray-menu-pointer-leave", () => {
		onLeave();
	});
}

export async function listenTrayIconState(
	onChange: (state: TrayIconState) => void,
): Promise<() => void> {
	if (!isTauriRuntime()) return () => {};
	return listen("tray-icon-state-changed", (event) => {
		const parsed = trayIconStateSchema.safeParse(event.payload);
		if (parsed.success) {
			onChange(parsed.data);
		}
	});
}

const providerAccountsChangedSchema = z.object({
	provider: z.enum(["codex", "platon", "meta", "openrouter"]),
});

export type QuotaProvider = z.infer<
	typeof providerAccountsChangedSchema
>["provider"];

/** Fires after the backend quota sync refreshes a provider's accounts. */
export async function listenProviderAccountsChanged(
	onChange: (provider: QuotaProvider) => void,
): Promise<() => void> {
	if (!isTauriRuntime()) return () => {};
	return listen("provider-accounts-changed", (event) => {
		const parsed = providerAccountsChangedSchema.safeParse(event.payload);
		if (parsed.success) {
			onChange(parsed.data.provider);
		}
	});
}
