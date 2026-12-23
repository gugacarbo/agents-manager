import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { ipc, toastMocks } = vi.hoisted(() => ({
	ipc: {
		getSystemMonitorEnabled: vi.fn(),
		saveSystemMonitorEnabled: vi.fn(),
		migrateSystemMonitorEnabled: vi.fn(),
	},
	toastMocks: { error: vi.fn(), success: vi.fn() },
}));

vi.mock("@/lib/ipc/system-monitor", () => ipc);
vi.mock("sonner", () => ({ toast: toastMocks }));

const STORAGE_KEY = "agents-manager-system-monitor-preferences";

/** Each test gets a fresh module, because the switch cache and the hydration are module state. */
async function loadPreferences() {
	vi.resetModules();
	return import("./system-monitor-preferences");
}

function storedPreferences(): Record<string, unknown> {
	return JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}");
}

describe("system monitor switch held by the backend", () => {
	beforeEach(() => {
		localStorage.clear();
		vi.clearAllMocks();
		ipc.getSystemMonitorEnabled.mockResolvedValue(true);
		ipc.saveSystemMonitorEnabled.mockImplementation(
			async (enabled: boolean) => enabled,
		);
		ipc.migrateSystemMonitorEnabled.mockImplementation(
			async (enabled: boolean) => enabled,
		);
	});

	it("loads the saved switch from the backend when localStorage has no legacy value", async () => {
		ipc.getSystemMonitorEnabled.mockResolvedValue(false);
		const preferences = await loadPreferences();

		const { result } = renderHook(() =>
			preferences.useSystemMonitorPreferences(),
		);

		await waitFor(() => expect(result.current.enabled).toBe(false));
		expect(ipc.migrateSystemMonitorEnabled).not.toHaveBeenCalled();
	});

	it("hands the localStorage value to the backend once and removes it from localStorage", async () => {
		localStorage.setItem(
			STORAGE_KEY,
			JSON.stringify({ enabled: false, intervalMs: 5000 }),
		);
		const preferences = await loadPreferences();

		const { result } = renderHook(() =>
			preferences.useSystemMonitorPreferences(),
		);

		await waitFor(() => expect(result.current.enabled).toBe(false));
		expect(ipc.migrateSystemMonitorEnabled).toHaveBeenCalledTimes(1);
		expect(ipc.migrateSystemMonitorEnabled).toHaveBeenCalledWith(false);
		expect(storedPreferences()).toEqual({ intervalMs: 5000 });
		expect(result.current.intervalMs).toBe(5000);
	});

	it("keeps a switch value that the backend already has when migrating", async () => {
		localStorage.setItem(STORAGE_KEY, JSON.stringify({ enabled: false }));
		ipc.migrateSystemMonitorEnabled.mockResolvedValue(true);
		const preferences = await loadPreferences();

		const { result } = renderHook(() =>
			preferences.useSystemMonitorPreferences(),
		);

		await waitFor(() => expect(storedPreferences()).toEqual({}));
		expect(result.current.enabled).toBe(true);
	});

	it("keeps the legacy value for the next start when the migration fails", async () => {
		localStorage.setItem(STORAGE_KEY, JSON.stringify({ enabled: false }));
		ipc.migrateSystemMonitorEnabled.mockRejectedValue(new Error("db locked"));
		const preferences = await loadPreferences();

		const { result } = renderHook(() =>
			preferences.useSystemMonitorPreferences(),
		);

		await waitFor(() =>
			expect(ipc.migrateSystemMonitorEnabled).toHaveBeenCalled(),
		);
		expect(storedPreferences()).toEqual({ enabled: false });
		expect(result.current.enabled).toBe(true);
	});

	it("switches off at once and saves the choice to the backend", async () => {
		const preferences = await loadPreferences();
		const { result } = renderHook(() =>
			preferences.useSystemMonitorPreferences(),
		);

		act(() => {
			preferences.setSystemMonitorEnabled(false);
		});

		expect(result.current.enabled).toBe(false);
		await waitFor(() =>
			expect(ipc.saveSystemMonitorEnabled).toHaveBeenCalledWith(false),
		);
		expect(storedPreferences()).not.toHaveProperty("enabled");
	});

	it("saves overlapping switches in the order they were made", async () => {
		const preferences = await loadPreferences();
		renderHook(() => preferences.useSystemMonitorPreferences());

		act(() => {
			preferences.setSystemMonitorEnabled(false);
			preferences.setSystemMonitorEnabled(true);
			preferences.setSystemMonitorEnabled(false);
		});

		await waitFor(() =>
			expect(ipc.saveSystemMonitorEnabled.mock.calls).toEqual([
				[false],
				[true],
				[false],
			]),
		);
	});

	it("goes back to the previous switch and shows the error when the save fails", async () => {
		ipc.saveSystemMonitorEnabled.mockRejectedValue(new Error("disk full"));
		const preferences = await loadPreferences();
		const { result } = renderHook(() =>
			preferences.useSystemMonitorPreferences(),
		);

		act(() => {
			preferences.setSystemMonitorEnabled(false);
		});
		expect(result.current.enabled).toBe(false);

		await waitFor(() => expect(result.current.enabled).toBe(true));
		expect(toastMocks.error).toHaveBeenCalledWith(expect.any(String), {
			description: "disk full",
		});
	});

	it("does not undo a later switch when an earlier save fails", async () => {
		let rejectFirst: (err: Error) => void = () => {};
		ipc.saveSystemMonitorEnabled
			.mockImplementationOnce(
				() =>
					new Promise<boolean>((_resolve, reject) => {
						rejectFirst = reject;
					}),
			)
			.mockImplementation(async (enabled: boolean) => enabled);
		const preferences = await loadPreferences();
		const { result } = renderHook(() =>
			preferences.useSystemMonitorPreferences(),
		);

		act(() => {
			preferences.setSystemMonitorEnabled(false);
		});
		act(() => {
			preferences.setSystemMonitorEnabled(true);
		});
		await waitFor(() =>
			expect(ipc.saveSystemMonitorEnabled).toHaveBeenCalledTimes(1),
		);
		await act(async () => {
			rejectFirst(new Error("disk full"));
		});

		await waitFor(() =>
			expect(ipc.saveSystemMonitorEnabled).toHaveBeenCalledTimes(2),
		);
		expect(result.current.enabled).toBe(true);
		expect(toastMocks.error).toHaveBeenCalledTimes(1);
	});
});
