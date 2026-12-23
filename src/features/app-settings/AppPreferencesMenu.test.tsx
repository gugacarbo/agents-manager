import { HotkeysProvider } from "@tanstack/react-hotkeys";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
	within,
} from "@testing-library/react";
import { toast } from "sonner";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ThemeProvider } from "@/components/shell/ThemeProvider";
import { EnvironmentSwitcher } from "@/features/environments";
import {
	type AppPreferences,
	appPreferencesQueryKey,
	getAppPreferences,
	setAppPreferences,
	updateAppPreferences,
} from "@/lib/ipc/preferences";
import { appHotkeys } from "@/lib/utils/app-hotkeys";
import { AppPreferencesMenu } from "./AppPreferencesMenu";

vi.mock("@/lib/ipc/preferences", async (original) => ({
	...(await original<typeof import("@/lib/ipc/preferences")>()),
	getAppPreferences: vi.fn(),
	setAppPreferences: vi.fn(),
	updateAppPreferences: vi.fn(),
}));

afterEach(() => {
	cleanup();
	vi.resetAllMocks();
	localStorage.clear();
});

function setup(desktop: boolean) {
	const client = new QueryClient({
		defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
	});
	let stored: AppPreferences = {
		minimizeToTray: true,
		trayShortcut: "Ctrl+Shift+A",
		launchOnStartup: true,
		quotaRefreshIntervalMins: 3,
	};
	vi.mocked(getAppPreferences).mockImplementation(async () => stored);
	vi.mocked(setAppPreferences).mockImplementation(async (value) => {
		stored = value;
		return value;
	});
	vi.mocked(updateAppPreferences).mockImplementation(async (mutate) => {
		const current = await vi.mocked(getAppPreferences)();
		return vi.mocked(setAppPreferences)(mutate(current));
	});
	render(
		<ThemeProvider defaultTheme="dark" storageKey="test-theme">
			<QueryClientProvider client={client}>
				<HotkeysProvider appHotkeys={appHotkeys}>
					<AppPreferencesMenu
						showTrayOption={desktop}
						environments={<EnvironmentSwitcher>{null}</EnvironmentSwitcher>}
					/>
				</HotkeysProvider>
			</QueryClientProvider>
		</ThemeProvider>,
	);
	fireEvent.click(screen.getByRole("button", { name: "Settings" }));
	if (desktop) fireEvent.click(screen.getByRole("button", { name: "Desktop" }));
	return client;
}

describe("app preferences dialog", () => {
	it("opens accessible settings and changes the persisted theme in browser preview", () => {
		setup(false);
		const dialog = screen.getByRole("dialog", { name: "Settings" });
		expect(
			within(dialog).queryByText("Run in background"),
		).not.toBeInTheDocument();
		fireEvent.click(within(dialog).getByRole("button", { name: /theme/i }));
		expect(localStorage.getItem("test-theme")).toBe("light");
		fireEvent.keyDown(document, { key: "Escape" });
		expect(
			screen.queryByRole("dialog", { name: "Settings" }),
		).not.toBeInTheDocument();
	});
	it("saves the background setting without changing the shortcut", async () => {
		const client = setup(true);
		const toggle = await screen.findByRole("switch", {
			name: "Run in background",
		});
		fireEvent.click(toggle);
		await waitFor(() =>
			expect(client.getQueryData(appPreferencesQueryKey)).toEqual({
				minimizeToTray: false,
				trayShortcut: "Ctrl+Shift+A",
				launchOnStartup: true,
				quotaRefreshIntervalMins: 3,
			}),
		);
	});
	it("saves the startup setting without changing the other preferences", async () => {
		const client = setup(true);
		const toggle = await screen.findByRole("switch", {
			name: "Start when you sign in",
		});
		expect(toggle).toHaveAttribute("aria-checked", "true");
		fireEvent.click(toggle);
		await waitFor(() =>
			expect(client.getQueryData(appPreferencesQueryKey)).toEqual({
				minimizeToTray: true,
				trayShortcut: "Ctrl+Shift+A",
				launchOnStartup: false,
				quotaRefreshIntervalMins: 3,
			}),
		);
	});
	it("returns from the shortcut editor without changing its value on cancel", async () => {
		setup(true);
		fireEvent.click(screen.getByRole("button", { name: "Shortcuts" }));
		fireEvent.click(
			await screen.findByRole("button", { name: /tray shortcut/i }),
		);
		expect(
			screen.getByRole("dialog", { name: "Tray menu shortcut" }),
		).toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
		expect(
			screen.getByRole("dialog", { name: "Settings" }),
		).toBeInTheDocument();
		expect(setAppPreferences).not.toHaveBeenCalled();
	});
	it("lets Tab leave the tray recorder and captures chords only while it is focused", async () => {
		setup(true);
		fireEvent.click(screen.getByRole("button", { name: "Shortcuts" }));
		fireEvent.click(
			await screen.findByRole("button", { name: /tray shortcut/i }),
		);
		const recorder = await screen.findByRole("button", {
			name: "Shortcut recorder",
		});
		recorder.focus();
		// Tab (even with modifiers) must not be captured as a shortcut: the
		// recorder leaves it alone (the dialog focus trap may still claim
		// the event to keep focus inside), so no validation error appears
		// and the current draft is unchanged.
		const tabEvent = new KeyboardEvent("keydown", {
			key: "Tab",
			shiftKey: true,
			bubbles: true,
			cancelable: true,
		});
		recorder.dispatchEvent(tabEvent);
		expect(screen.queryByRole("alert")).not.toBeInTheDocument();
		expect(within(recorder).getByText("A")).toBeInTheDocument();
		// A chord typed while the recorder is focused is captured.
		fireEvent.keyDown(recorder, {
			key: "b",
			code: "KeyB",
			ctrlKey: true,
			shiftKey: true,
		});
		expect(await screen.findByText("B")).toBeInTheDocument();
	});

	it("keeps the saved setting when an update fails", async () => {
		const client = setup(true);
		const report = vi.spyOn(toast, "error").mockImplementation(() => "error");
		vi.mocked(setAppPreferences).mockRejectedValueOnce(new Error("failed"));
		fireEvent.click(
			await screen.findByRole("switch", { name: "Run in background" }),
		);
		await waitFor(() => expect(report).toHaveBeenCalled());
		expect(client.getQueryData(appPreferencesQueryKey)).toEqual({
			minimizeToTray: true,
			trayShortcut: "Ctrl+Shift+A",
			launchOnStartup: true,
			quotaRefreshIntervalMins: 3,
		});
		report.mockRestore();
	});

	it("reports a read error and offers retry", async () => {
		vi.mocked(getAppPreferences).mockRejectedValue(new Error("failed"));
		const client = new QueryClient({
			defaultOptions: { queries: { retry: false } },
		});
		render(
			<ThemeProvider>
				<QueryClientProvider client={client}>
					<HotkeysProvider appHotkeys={appHotkeys}>
						<AppPreferencesMenu
							showTrayOption
							environments={<EnvironmentSwitcher>{null}</EnvironmentSwitcher>}
						/>
					</HotkeysProvider>
				</QueryClientProvider>
			</ThemeProvider>,
		);
		fireEvent.click(screen.getByRole("button", { name: "Settings" }));
		fireEvent.click(screen.getByRole("button", { name: "Desktop" }));
		expect(await screen.findByText(/could not load/i)).toBeInTheDocument();
	});
});

it("persists the selected quota display", async () => {
	setup(false);
	fireEvent.click(screen.getByRole("button", { name: "Quota display" }));
	fireEvent.click(screen.getByRole("combobox", { name: "Show quota as" }));
	fireEvent.click(await screen.findByRole("option", { name: "Remaining" }));
	expect(localStorage.getItem("agents-manager-quota-display")).toBe(
		"remaining",
	);
});

it("shows the tray shortcut above app shortcuts and outside Desktop", async () => {
	setup(true);
	expect(
		screen.queryByRole("button", { name: /Tray shortcut:/i }),
	).not.toBeInTheDocument();
	fireEvent.click(screen.getByRole("button", { name: "Shortcuts" }));
	expect(
		await screen.findByRole("button", { name: /Tray shortcut:/i }),
	).toBeInTheDocument();
	expect(
		screen
			.getByText("Tray shortcut")
			.compareDocumentPosition(screen.getByText("Open command palette")) &
			Node.DOCUMENT_POSITION_FOLLOWING,
	).toBeTruthy();
});

it("opens tray indicator help from the Help link at the bottom of the settings sidebar", async () => {
	setup(false);
	const dialog = screen.getByRole("dialog", { name: "Settings" });
	const helpLink = within(dialog).getByRole("button", { name: "Help" });
	expect(helpLink.dataset.slot).toBe("button");
	fireEvent.click(helpLink);
	expect(
		await within(dialog).findByRole("heading", { name: "Tray indicator" }),
	).toBeInTheDocument();
	expect(within(dialog).getAllByText(/outer ring/i).length).toBeGreaterThan(0);
	expect(within(dialog).getAllByText(/inner hexagon/i).length).toBeGreaterThan(
		0,
	);
	expect(
		within(dialog).getAllByText(/weekly bottleneck/i).length,
	).toBeGreaterThan(0);
	expect(
		within(dialog).getByRole("button", { name: "Back to settings" }),
	).toBeInTheDocument();
});

it("opens environment configuration from settings", async () => {
	setup(false);
	fireEvent.click(screen.getByRole("button", { name: "Environments" }));
	expect(
		await screen.findByText("No SSH environments added yet."),
	).toBeInTheDocument();
	fireEvent.click(screen.getByRole("button", { name: "Add SSH environment" }));
	expect(
		await screen.findByText("Add SSH environment", { selector: "h2" }),
	).toBeInTheDocument();
});

it("shows and persists System monitor settings only in desktop mode", async () => {
	localStorage.clear();
	setup(false);
	expect(
		screen.queryByRole("button", { name: "System monitor" }),
	).not.toBeInTheDocument();

	setup(true);
	fireEvent.click(screen.getByRole("button", { name: "System monitor" }));
	expect(
		await screen.findByRole("heading", { name: "System monitor" }),
	).toBeInTheDocument();
	const gpuSwitch = screen.getByRole("switch", { name: "GPU" });
	expect(gpuSwitch).toHaveAttribute("aria-checked", "true");
	fireEvent.click(gpuSwitch);
	expect(gpuSwitch).toHaveAttribute("aria-checked", "false");
	expect(
		JSON.parse(
			localStorage.getItem("agents-manager-system-monitor-preferences") ?? "{}",
		).metrics.gpu,
	).toBe(false);
});
