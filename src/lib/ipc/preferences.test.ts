import { beforeEach, describe, expect, it, vi } from "vitest";
import { getAppPreferences, setAppPreferences } from "./preferences";

const isTauriRuntimeMock = vi.fn<() => boolean>();
const getAppPreferencesCommandMock = vi.fn();
const setAppPreferencesCommandMock = vi.fn();

vi.mock("./agents", () => ({
	isTauriRuntime: () => isTauriRuntimeMock(),
}));

vi.mock("../../bindings/tauri", () => ({
	commands: {
		getAppPreferences: () => getAppPreferencesCommandMock(),
		setAppPreferences: (prefs: unknown) => setAppPreferencesCommandMock(prefs),
	},
}));

describe("preferences", () => {
	beforeEach(() => {
		isTauriRuntimeMock.mockReset();
		getAppPreferencesCommandMock.mockReset();
		setAppPreferencesCommandMock.mockReset();
	});

	it("returns fallback defaults outside Tauri runtime", async () => {
		isTauriRuntimeMock.mockReturnValue(false);

		await expect(getAppPreferences()).resolves.toEqual({
			minimizeToTray: true,
			trayShortcut: null,
			launchOnStartup: true,
			quotaRefreshIntervalMins: 3,
		});
		await expect(
			setAppPreferences({
				minimizeToTray: false,
				trayShortcut: "Ctrl+Alt+A",
				launchOnStartup: false,
				quotaRefreshIntervalMins: null,
			}),
		).resolves.toEqual({
			minimizeToTray: false,
			trayShortcut: "Ctrl+Alt+A",
			launchOnStartup: false,
			quotaRefreshIntervalMins: null,
		});
		expect(getAppPreferencesCommandMock).not.toHaveBeenCalled();
		expect(setAppPreferencesCommandMock).not.toHaveBeenCalled();
	});

	it("delegates to Tauri commands and formats IPC errors", async () => {
		isTauriRuntimeMock.mockReturnValue(true);
		getAppPreferencesCommandMock.mockResolvedValueOnce({
			minimizeToTray: false,
			trayShortcut: "Super+Shift+A",
			launchOnStartup: false,
			quotaRefreshIntervalMins: 5,
		});
		await expect(getAppPreferences()).resolves.toEqual({
			minimizeToTray: false,
			trayShortcut: "Super+Shift+A",
			launchOnStartup: false,
			quotaRefreshIntervalMins: 5,
		});

		getAppPreferencesCommandMock.mockRejectedValueOnce({
			IoError: { message: "unreadable" },
		});
		await expect(getAppPreferences()).rejects.toThrow("I/O error: unreadable");

		setAppPreferencesCommandMock.mockResolvedValueOnce({
			minimizeToTray: true,
			trayShortcut: null,
			launchOnStartup: true,
			quotaRefreshIntervalMins: 3,
		});
		await expect(
			setAppPreferences({
				minimizeToTray: true,
				trayShortcut: null,
				launchOnStartup: true,
				quotaRefreshIntervalMins: 3,
			}),
		).resolves.toEqual({
			minimizeToTray: true,
			trayShortcut: null,
			launchOnStartup: true,
			quotaRefreshIntervalMins: 3,
		});

		setAppPreferencesCommandMock.mockRejectedValueOnce("PermissionDenied");
		await expect(
			setAppPreferences({
				minimizeToTray: true,
				trayShortcut: null,
				launchOnStartup: true,
				quotaRefreshIntervalMins: 3,
			}),
		).rejects.toThrow("PermissionDenied");
	});
});
