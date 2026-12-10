import { relaunch } from "@tauri-apps/plugin-process";
import { check } from "@tauri-apps/plugin-updater";
import { afterEach, describe, expect, it, vi } from "vitest";
import { checkForAppUpdate } from "@/lib/ipc/updater";

vi.mock("@/lib/ipc/agents", () => ({ isTauriRuntime: () => true }));
vi.mock("@tauri-apps/plugin-process", () => ({ relaunch: vi.fn() }));
vi.mock("@tauri-apps/plugin-updater", () => ({ check: vi.fn() }));

afterEach(() => {
	vi.resetAllMocks();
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
		vi.mocked(check).mockResolvedValue({
			version: "0.3.0",
			currentVersion: "0.2.0",
			downloadAndInstall,
		} as unknown as Awaited<ReturnType<typeof check>>);

		const banner = await checkForAppUpdate();
		const settings = await checkForAppUpdate();
		const first = banner?.installAndRelaunch();
		const second = settings?.installAndRelaunch();
		finishInstall();
		await Promise.all([first, second]);

		expect(downloadAndInstall).toHaveBeenCalledTimes(1);
		expect(relaunch).toHaveBeenCalledTimes(1);
	});
});
