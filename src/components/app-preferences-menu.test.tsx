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
import { ThemeProvider } from "@/components/theme-provider";
import { appHotkeys } from "@/lib/app-hotkeys";
import {
	appPreferencesQueryKey,
	getAppPreferences,
	setAppPreferences,
} from "@/lib/preferences";
import { AppPreferencesMenu } from "./app-preferences-menu";

vi.mock("@/lib/preferences", async (original) => ({
	...(await original<typeof import("@/lib/preferences")>()),
	getAppPreferences: vi.fn(),
	setAppPreferences: vi.fn(),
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
	vi.mocked(getAppPreferences).mockResolvedValue({
		minimizeToTray: true,
		trayShortcut: "Ctrl+Shift+A",
	});
	vi.mocked(setAppPreferences).mockImplementation(async (value) => value);
	render(
		<ThemeProvider defaultTheme="dark" storageKey="test-theme">
			<QueryClientProvider client={client}>
				<HotkeysProvider appHotkeys={appHotkeys}>
					<AppPreferencesMenu showTrayOption={desktop} />
				</HotkeysProvider>
			</QueryClientProvider>
		</ThemeProvider>,
	);
	fireEvent.pointerDown(
		screen.getByRole("button", { name: "App preferences" }),
		{ button: 0, ctrlKey: false },
	);
	fireEvent.click(screen.getByRole("menuitem", { name: "Settings" }));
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
			}),
		);
	});
	it("returns from the shortcut editor without changing its value on cancel", async () => {
		setup(true);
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
						<AppPreferencesMenu showTrayOption />
					</HotkeysProvider>
				</QueryClientProvider>
			</ThemeProvider>,
		);
		fireEvent.pointerDown(
			screen.getByRole("button", { name: "App preferences" }),
			{ button: 0, ctrlKey: false },
		);
		fireEvent.click(screen.getByRole("menuitem", { name: "Settings" }));
		expect(await screen.findByText(/could not load/i)).toBeInTheDocument();
	});
});

it("persists the selected quota display", async () => {
	setup(false);
	fireEvent.click(screen.getByRole("combobox", { name: "Show quota as" }));
	fireEvent.click(await screen.findByRole("option", { name: "Remaining" }));
	expect(localStorage.getItem("agents-manager-quota-display")).toBe(
		"remaining",
	);
});
