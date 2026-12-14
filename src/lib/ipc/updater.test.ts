import { relaunch } from "@tauri-apps/plugin-process";
import { check } from "@tauri-apps/plugin-updater";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
	bundleFormatFromUrl,
	checkForAppUpdate,
	formatUpdateError,
	needsElevationWarning,
	UPDATE_CHECK_TIMEOUT_MS,
	UPDATE_DOWNLOAD_TIMEOUT_MS,
} from "@/lib/ipc/updater";

vi.mock("@/lib/ipc/agents", () => ({ isTauriRuntime: () => true }));
vi.mock("@tauri-apps/plugin-process", () => ({ relaunch: vi.fn() }));
vi.mock("@tauri-apps/plugin-updater", () => ({ check: vi.fn() }));

afterEach(() => {
	vi.resetAllMocks();
});

function fakeUpdate(
	overrides: Record<string, unknown> = {},
): Awaited<ReturnType<typeof check>> {
	return {
		version: "0.3.0",
		currentVersion: "0.2.0",
		downloadAndInstall: vi.fn().mockResolvedValue(undefined),
		close: vi.fn().mockResolvedValue(undefined),
		...overrides,
	} as unknown as Awaited<ReturnType<typeof check>>;
}

describe("bundleFormatFromUrl", () => {
	it("derives the bundle kind from the manifest URL", () => {
		expect(bundleFormatFromUrl("https://x/app_1.deb")).toBe("deb");
		expect(bundleFormatFromUrl("https://x/app.rpm?dl=1")).toBe("rpm");
		expect(bundleFormatFromUrl("https://x/app.AppImage")).toBe("appimage");
		expect(bundleFormatFromUrl("https://x/app.dmg")).toBe("dmg");
		expect(bundleFormatFromUrl(undefined)).toBe("unknown");
		expect(bundleFormatFromUrl(42)).toBe("unknown");
		expect(bundleFormatFromUrl("https://x/noext")).toBe("unknown");
	});

	it("exposes the derived format on the checked update", async () => {
		vi.mocked(check).mockResolvedValue(
			fakeUpdate({ rawJson: { url: "https://x/app_1.deb" } }),
		);
		const update = await checkForAppUpdate();
		expect(update?.bundleFormat).toBe("deb");
	});
});

describe("needsElevationWarning", () => {
	it("warns for deb/rpm and fails safe for unknown/absent formats", () => {
		expect(needsElevationWarning("deb")).toBe(true);
		expect(needsElevationWarning("rpm")).toBe(true);
		expect(needsElevationWarning("unknown")).toBe(true);
		expect(needsElevationWarning(undefined)).toBe(true);
	});

	it("does not warn for self-contained bundle formats", () => {
		expect(needsElevationWarning("appimage")).toBe(false);
		expect(needsElevationWarning("dmg")).toBe(false);
		expect(needsElevationWarning("app")).toBe(false);
		expect(needsElevationWarning("exe")).toBe(false);
		expect(needsElevationWarning("msi")).toBe(false);
	});
});

describe("formatUpdateError", () => {
	it("uses a phase-specific neutral fallback", () => {
		expect(formatUpdateError(new Error(""), "check")).toBe(
			"Could not complete the update check.",
		);
		expect(formatUpdateError(new Error(""), "install")).toBe(
			"Could not complete the update installation.",
		);
		expect(formatUpdateError(new Error("boom"), "install")).toBe("boom");
	});
});

describe("installAndRelaunch", () => {
	it("runs a single install when it is triggered twice at once", async () => {
		let finishInstall = () => {};
		const downloadAndInstall = vi.fn(
			() =>
				new Promise<void>((resolve) => {
					finishInstall = resolve;
				}),
		);
		vi.mocked(check).mockResolvedValue(
			fakeUpdate({ downloadAndInstall }) as Awaited<ReturnType<typeof check>>,
		);

		const banner = await checkForAppUpdate();
		const settings = await checkForAppUpdate();
		const first = banner?.installAndRelaunch();
		const second = settings?.installAndRelaunch();
		finishInstall();
		await Promise.all([first, second]);

		expect(downloadAndInstall).toHaveBeenCalledTimes(1);
		expect(relaunch).toHaveBeenCalledTimes(1);
	});

	it("shares progress with a second caller that subscribes mid-install", async () => {
		let emitProgress: ((event: unknown) => void) | undefined;
		let finishInstall: (() => void) | undefined;
		const downloadAndInstall = vi.fn(
			(onEvent: (event: unknown) => void) =>
				new Promise<void>((resolve) => {
					emitProgress = onEvent;
					finishInstall = resolve;
				}),
		);
		vi.mocked(check).mockResolvedValue(fakeUpdate({ downloadAndInstall }));

		const update = await checkForAppUpdate();
		const firstProgress = vi.fn();
		const install = update?.installAndRelaunch(firstProgress);
		emitProgress?.({
			event: "Started",
			data: { contentLength: 100 },
		});
		expect(firstProgress).toHaveBeenCalledWith({
			downloaded: 0,
			total: 100,
		});

		// Second surface subscribes late: replays last progress, then shares updates.
		const secondProgress = vi.fn();
		const secondInstall = update?.installAndRelaunch(secondProgress);
		expect(secondProgress).toHaveBeenCalledWith({
			downloaded: 0,
			total: 100,
		});
		emitProgress?.({
			event: "Progress",
			data: { chunkLength: 40 },
		});
		expect(secondProgress).toHaveBeenCalledWith({
			downloaded: 40,
			total: 100,
		});
		expect(downloadAndInstall).toHaveBeenCalledTimes(1);

		finishInstall?.();
		await Promise.all([install, secondInstall]);
	});

	it("passes explicit timeouts to check and download", async () => {
		const downloadAndInstall = vi.fn().mockResolvedValue(undefined);
		vi.mocked(check).mockResolvedValue(fakeUpdate({ downloadAndInstall }));

		const update = await checkForAppUpdate();
		expect(check).toHaveBeenCalledWith({
			timeout: UPDATE_CHECK_TIMEOUT_MS,
		});
		await update?.installAndRelaunch();
		expect(downloadAndInstall).toHaveBeenCalledWith(expect.any(Function), {
			timeout: UPDATE_DOWNLOAD_TIMEOUT_MS,
		});
	});

	it("closes the previous Update when a new check supersedes it", async () => {
		const firstClose = vi.fn().mockResolvedValue(undefined);
		const secondClose = vi.fn().mockResolvedValue(undefined);
		vi.mocked(check)
			.mockResolvedValueOnce(fakeUpdate({ close: firstClose }))
			.mockResolvedValueOnce(fakeUpdate({ close: secondClose }));

		await checkForAppUpdate();
		const second = await checkForAppUpdate();
		expect(firstClose).toHaveBeenCalledTimes(1);

		await second?.close();
		expect(secondClose).toHaveBeenCalledTimes(1);
	});
});
