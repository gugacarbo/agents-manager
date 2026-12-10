import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { isTauriRuntime } from "@/lib/ipc/agents";

export type UpdateDownloadProgress = {
	downloaded: number;
	total: number | null;
};

export type AvailableUpdate = {
	version: string;
	currentVersion: string;
	date: string | null;
	body: string | null;
	installAndRelaunch: (
		onProgress?: (progress: UpdateDownloadProgress) => void,
	) => Promise<void>;
};

export function formatUpdateError(error: unknown): string {
	if (error instanceof Error && error.message.trim()) {
		return error.message.trim();
	}
	if (typeof error === "string" && error.trim()) {
		return error.trim();
	}
	return "Could not complete the update check.";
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

export async function checkForAppUpdate(): Promise<AvailableUpdate | null> {
	if (!isTauriRuntime()) {
		return null;
	}
	const update = await check();
	if (!update) {
		return null;
	}
	return {
		version: update.version,
		currentVersion: update.currentVersion,
		date: update.date ?? null,
		body: update.body ?? null,
		installAndRelaunch: (onProgress) => {
			installInFlight ??= downloadInstallAndRelaunch(
				update,
				onProgress,
			).finally(() => {
				installInFlight = null;
			});
			return installInFlight;
		},
	};
}

async function downloadInstallAndRelaunch(
	update: Update,
	onProgress?: (progress: UpdateDownloadProgress) => void,
): Promise<void> {
	let downloaded = 0;
	let total: number | null = null;
	await update.downloadAndInstall((event) => {
		if (event.event === "Started") {
			total = event.data.contentLength ?? null;
			downloaded = 0;
			onProgress?.({ downloaded, total });
		} else if (event.event === "Progress") {
			downloaded += event.data.chunkLength;
			onProgress?.({ downloaded, total });
		} else if (event.event === "Finished") {
			onProgress?.({ downloaded: total ?? downloaded, total });
		}
	});
	await relaunch();
}
