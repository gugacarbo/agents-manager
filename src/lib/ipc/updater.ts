import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { i18n } from "@/lib/i18n";
import { isTauriRuntime } from "@/lib/ipc/agents";

export type UpdateDownloadProgress = {
	downloaded: number;
	total: number | null;
};

/**
 * Installer bundle kind inferred from the manifest URL. The plugin's
 * `Update` exposes no typed platform/bundle field (only `rawJson`), so this
 * is derived from `rawJson.url`'s extension and stays `unknown` when that
 * field is absent.
 */
export type UpdateBundleFormat =
	| "deb"
	| "rpm"
	| "appimage"
	| "dmg"
	| "app"
	| "exe"
	| "msi"
	| "unknown";

export function bundleFormatFromUrl(url: unknown): UpdateBundleFormat {
	if (typeof url !== "string") return "unknown";
	const clean = url.split(/[?#]/)[0]?.toLowerCase() ?? "";
	if (clean.endsWith(".deb")) return "deb";
	if (clean.endsWith(".rpm")) return "rpm";
	if (clean.endsWith(".appimage")) return "appimage";
	if (clean.endsWith(".dmg")) return "dmg";
	if (clean.endsWith(".tar.gz")) return "app";
	if (clean.endsWith(".exe")) return "exe";
	if (clean.endsWith(".msi")) return "msi";
	return "unknown";
}

/**
 * Whether the install may prompt for elevation (pkexec for deb/rpm).
 * Fail-safe: `unknown`/absent formats also warn. A missing URL hides
 * whether the bundle needs pkexec; showing a generic elevation warning
 * that turns out unnecessary is cheaper than silently springing a
 * pkexec prompt after a ~100MB download.
 */
export function needsElevationWarning(
	bundleFormat: UpdateBundleFormat | undefined,
): boolean {
	return (
		bundleFormat === "deb" ||
		bundleFormat === "rpm" ||
		bundleFormat === "unknown" ||
		bundleFormat === undefined
	);
}

export type AvailableUpdate = {
	version: string;
	currentVersion: string;
	date: string | null;
	body: string | null;
	/** Bundle kind derived from the manifest URL; see {@link UpdateBundleFormat}. */
	bundleFormat?: UpdateBundleFormat;
	installAndRelaunch: (
		onProgress?: (progress: UpdateDownloadProgress) => void,
	) => Promise<void>;
	/** Releases the underlying plugin `Update` resource held by the backend. */
	close: () => Promise<void>;
};

/** Check must not hang forever: 30s for the small metadata request. */
export const UPDATE_CHECK_TIMEOUT_MS = 30_000;
/** Download gets a generous but finite budget instead of the plugin default (no timeout). */
export const UPDATE_DOWNLOAD_TIMEOUT_MS = 15 * 60_000;

export function formatUpdateError(
	error: unknown,
	phase: "check" | "install" = "check",
): string {
	if (error instanceof Error && error.message.trim()) {
		return error.message.trim();
	}
	if (typeof error === "string" && error.trim()) {
		return error.trim();
	}
	return phase === "install"
		? i18n.t("settings.updates.installerrorfallback")
		: i18n.t("settings.updates.checkerrorfallback");
}

export async function getAppVersion(): Promise<string | null> {
	if (!isTauriRuntime()) {
		return null;
	}
	return getVersion();
}

/**
 * The install in progress, shared by every caller in this window. Two installs at once rewrite the
 * same AppImage: the first one to finish relaunches and exits the process while the other is still
 * writing, leaving a truncated, non-executable file behind.
 */
let installInFlight: Promise<void> | null = null;

/** Every progress listener registered for the shared install (banner + settings panel). */
const progressListeners = new Set<(progress: UpdateDownloadProgress) => void>();
let lastProgress: UpdateDownloadProgress | null = null;

function broadcastProgress(progress: UpdateDownloadProgress) {
	lastProgress = progress;
	for (const listener of progressListeners) {
		listener(progress);
	}
}

/** The plugin `Update` currently handed out; superseded ones are closed to release the Rust resource. */
let activeUpdate: Update | null = null;

async function closeUpdate(update: Update | null) {
	if (!update) return;
	if (activeUpdate === update) {
		activeUpdate = null;
	}
	try {
		await update.close();
	} catch {
		/* Already released (e.g. by a previous check): nothing to do. */
	}
}

export async function checkForAppUpdate(): Promise<AvailableUpdate | null> {
	if (!isTauriRuntime()) {
		return null;
	}
	const update = await check({ timeout: UPDATE_CHECK_TIMEOUT_MS });
	if (!update) {
		return null;
	}
	// Close the previous check's resource before handing out the new one;
	// with an infinite staleTime the old object would otherwise leak.
	const previous = activeUpdate;
	activeUpdate = update;
	await closeUpdate(previous);
	return {
		version: update.version,
		currentVersion: update.currentVersion,
		date: update.date ?? null,
		body: update.body ?? null,
		bundleFormat: bundleFormatFromUrl(update.rawJson?.url),
		close: () => closeUpdate(update),
		installAndRelaunch: (onProgress) => {
			if (onProgress) {
				progressListeners.add(onProgress);
				// A late subscriber (the second UI surface) immediately sees
				// the latest known progress instead of staying blank.
				if (lastProgress) {
					onProgress(lastProgress);
				}
			}
			installInFlight ??= downloadInstallAndRelaunch(update).finally(() => {
				installInFlight = null;
				lastProgress = null;
			});
			const shared = installInFlight;
			if (!onProgress) {
				return shared;
			}
			return shared.finally(() => {
				progressListeners.delete(onProgress);
			});
		},
	};
}

async function downloadInstallAndRelaunch(update: Update): Promise<void> {
	let downloaded = 0;
	let total: number | null = null;
	await update.downloadAndInstall(
		(event) => {
			if (event.event === "Started") {
				total = event.data.contentLength ?? null;
				downloaded = 0;
				broadcastProgress({ downloaded, total });
			} else if (event.event === "Progress") {
				downloaded += event.data.chunkLength;
				broadcastProgress({ downloaded, total });
			} else if (event.event === "Finished") {
				broadcastProgress({ downloaded: total ?? downloaded, total });
			}
		},
		{ timeout: UPDATE_DOWNLOAD_TIMEOUT_MS },
	);
	// Success path relaunches (and exits) right after; release the resource.
	await closeUpdate(update);
	await relaunch();
}
