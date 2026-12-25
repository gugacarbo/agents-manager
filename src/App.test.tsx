import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
	within,
} from "@testing-library/react";
import { toast } from "sonner";
import { afterEach, describe, expect, it, vi } from "vitest";
import { agentKindSchema, agentSummarySchema } from "@/lib/ipc/schemas";
import { App } from "./App";
import { CodeEditor } from "./components/widgets/CodeEditor";

function renderApp() {
	const queryClient = new QueryClient({
		defaultOptions: {
			queries: {
				retry: false,
			},
		},
	});

	return render(
		<QueryClientProvider client={queryClient}>
			<App />
		</QueryClientProvider>,
	);
}

afterEach(() => {
	toast.dismiss();
	cleanup();
	localStorage.removeItem("coding-plans-favorite-accounts");
	clearMocks();
	delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
	window.location.hash = "";
});

describe("agentSummarySchema", () => {
	it("accepts valid agent summaries", () => {
		const validDetected = agentSummarySchema.parse({
			kind: "claude-code",
			name: "Claude Code",
			detection: { status: "detected", path: "/home/user/.claude" },
		});

		const validFallback = agentSummarySchema.parse({
			kind: "codex",
			name: "Codex",
			detection: { status: "missing" },
		});

		expect(validDetected.detection).toEqual({
			status: "detected",
			path: "/home/user/.claude",
		});
		expect(validFallback.detection).toEqual({ status: "missing" });
		expect(agentKindSchema.options).toEqual([
			"claude-code",
			"codex",
			"antigravity",
		]);
	});

	it("rejects invalid agent kinds, empty names, and wrong types", () => {
		expect(() =>
			agentSummarySchema.parse({
				kind: "unknown-agent",
				name: "Unknown",
				detection: { status: "missing" },
			}),
		).toThrow();

		expect(() =>
			agentSummarySchema.parse({
				kind: "antigravity",
				name: "",
				detection: { status: "detected", path: null },
			}),
		).toThrow();

		expect(() =>
			agentSummarySchema.parse({
				kind: "codex",
				name: "Codex",
				detection: { status: "detected", path: "" },
			}),
		).toThrow();
	});
});

describe("App", () => {
	it("renders the tray with system monitor sensors through the real entry point", async () => {
		window.location.hash = "#/tray-menu";
		mockWindows("tray-menu");
		mockIPC((command) => {
			if (command === "get_claude_switcher_state") {
				return {
					accounts: [],
					activeAccountId: null,
					sshImport: false,
					lastSwitchAt: null,
					desktopRunning: false,
					persistFailed: false,
				};
			}
			if (command === "get_tray_icon_state") {
				return {
					primaryAccountKey: null,
					effectivePrimaryAccountKey: null,
					extrasExpanded: false,
					canExpandExtras: false,
					monitorIconsExpanded: true,
					canExpandMonitorIcons: true,
				};
			}
			if (command === "get_system_metrics") {
				return {
					cpu: null,
					ram: null,
					swap: null,
					gpu: null,
					network: null,
					storage: null,
					power: null,
				};
			}
			return null;
		});

		renderApp();

		expect(
			await screen.findByRole("button", {
				name: "Monitor: hide enabled system monitor sensors",
			}),
		).toBeVisible();
		expect(screen.getByRole("button", { name: "Quit" })).toBeVisible();
		expect(screen.queryByText("Telemetry unavailable")).toBeNull();
	});

	it.each([
		["main", "#/accounts/claude", "group", "5-hour quota", "Refresh quotas"],
		["tray-menu", "#/tray-menu", "list", "Claude accounts", "Refresh quotas"],
	])(
		"updates the open %s window when a quota read completes elsewhere",
		async (label, hash, role, name, refreshLabel) => {
			localStorage.setItem(
				"coding-plans-favorite-accounts",
				JSON.stringify(["claude:personal"]),
			);
			let session = 81;
			let finishRefresh = () => {};
			let startedRefresh = false;
			window.location.hash = hash;
			mockWindows(label);
			mockIPC(
				(command, args) => {
					if (
						command !== "get_claude_switcher_state" &&
						command !== "refresh_claude_desktop_quotas"
					)
						return null;
					const state = {
						accounts: [
							{
								uuid: "personal",
								orgUuid: "org-personal",
								displayName: "Personal",
								email: "personal@example.com",
								plan: "pro",
								active: true,
								usage: {
									session,
									sessionReset: null,
									weekly: 77,
									weeklyReset: null,
									checkedAt: "2026-12-03T16:38:44Z",
								},
								problem: null,
								quotaIcon: {
									outerPct: 76,
									outerTone: "warning",
									outerTrackTone: "warning",
									innerPct: 85.5,
									innerTone: "warning",
									innerTrackTone: "neutral",
									showExclamation: false,
									offline: false,
								},
							},
						],
						activeAccountId: "personal",
						sshImport: false,
						lastSwitchAt: null,
						desktopRunning: false,
						persistFailed: false,
					};
					if (command === "get_claude_switcher_state") return state;
					// The canonical query also fetches via refresh-all (force
					// falsy): resolve those immediately and only defer the
					// manual refresh (force: true) the test drives.
					if ((args as { force?: unknown } | undefined)?.force !== true)
						return state;
					return new Promise<typeof state>((resolve) => {
						startedRefresh = true;
						finishRefresh = () => resolve(state);
					});
				},
				{ shouldMockEvents: true },
			);
			renderApp();
			const quotas = within(await screen.findByRole(role, { name }));
			expect(await quotas.findByText("81%")).toBeInTheDocument();
			fireEvent.click(screen.getByRole("button", { name: refreshLabel }));
			await waitFor(() => expect(startedRefresh).toBe(true));

			session = 83.4;
			await act(() =>
				emit("claude-switcher-state-changed", {
					accounts: [
						{
							uuid: "personal",
							orgUuid: "org-personal",
							displayName: "Personal",
							email: "personal@example.com",
							plan: "pro",
							active: true,
							usage: {
								session,
								sessionReset: null,
								weekly: 77,
								weeklyReset: null,
								checkedAt: "2026-12-03T16:38:44Z",
							},
							problem: null,
							quotaIcon: {
								outerPct: 66.4,
								outerTone: "warning",
								outerTrackTone: "warning",
								innerPct: 85.5,
								innerTone: "warning",
								innerTrackTone: "neutral",
								showExclamation: false,
								offline: false,
							},
						},
					],
					activeAccountId: "personal",
					sshImport: false,
					lastSwitchAt: null,
					desktopRunning: false,
					persistFailed: false,
				}),
			);

			expect(await quotas.findByText("83%")).toBeInTheDocument();

			await act(async () => finishRefresh());
			await waitFor(() =>
				expect(
					screen.getByRole("button", { name: refreshLabel }),
				).toBeEnabled(),
			);
			expect(quotas.getByText("83%")).toBeInTheDocument();
			expect(quotas.queryByText("81%")).not.toBeInTheDocument();
		},
	);

	it("rounds only the restored desktop window as its native state changes", async () => {
		let maximized = false;
		let fullscreen = false;
		mockWindows("main");
		mockIPC((command) => {
			if (command === "plugin:window|is_maximized") return maximized;
			if (command === "plugin:window|is_fullscreen") return fullscreen;
			return [];
		});
		renderApp();

		const frame = document.documentElement;
		const className = "desktop-window-rounded";
		await waitFor(() => expect(frame).toHaveClass(className));
		// The shell locks html/body height+overflow so the document never scrolls.
		await expect(frame).toHaveClass("desktop-app-shell");

		maximized = true;
		fireEvent.resize(window);
		await waitFor(() => expect(frame).not.toHaveClass(className));

		maximized = false;
		fireEvent.resize(window);
		await waitFor(() => expect(frame).toHaveClass(className));

		fullscreen = true;
		fireEvent.resize(window);
		await waitFor(() => expect(frame).not.toHaveClass(className));

		fullscreen = false;
		fireEvent.resize(window);
		await waitFor(() => expect(frame).toHaveClass(className));
	});

	it.each([
		["Minimize window", "minimize"],
		["Maximize window", "toggle_maximize"],
		["Close window", "close"],
	])("routes %s to the current desktop window", async (name, command) => {
		const windowCommands: unknown[][] = [];
		mockWindows("main");
		mockIPC((cmd, args) => {
			if (/^plugin:window\|(minimize|toggle_maximize|close)$/.test(cmd)) {
				windowCommands.push([cmd, args]);
			}
			return [];
		});
		renderApp();

		const controls = await screen.findByRole("group", {
			name: "Window controls",
		});
		fireEvent.click(within(controls).getByRole("button", { name }));

		expect(windowCommands).toEqual([
			[`plugin:window|${command}`, { label: "main" }],
		]);
	});

	it("renders search followed by the preferences dialog in the desktop toolbar and switches maximize to restore when expanded", async () => {
		let maximized = false;
		let fullscreen = false;
		const windowCommands: unknown[][] = [];
		mockWindows("main");
		mockIPC((cmd, args) => {
			if (cmd === "plugin:window|is_maximized") return maximized;
			if (cmd === "plugin:window|is_fullscreen") return fullscreen;
			if (cmd === "get_app_preferences") return { minimizeToTray: true };
			if (
				cmd === "plugin:window|toggle_maximize" ||
				cmd === "plugin:window|set_fullscreen"
			) {
				windowCommands.push([cmd, args]);
			}
			return [];
		});
		renderApp();

		const titleBar = await screen.findByTestId("desktop-title-bar");
		const prefsTrigger = screen.getByRole("button", {
			name: "Settings",
		});
		expect(prefsTrigger.closest('[data-slot="sidebar-footer"]')).not.toBeNull();

		expect(
			within(titleBar).getByRole("button", { name: "Maximize window" }),
		).toBeInTheDocument();

		fireEvent.click(prefsTrigger);
		const menu = await screen.findByRole("dialog", { name: "Settings" });
		expect(
			within(menu).getByRole("button", { name: /Theme/i }),
		).toBeInTheDocument();
		fireEvent.click(within(menu).getByRole("button", { name: "Desktop" }));
		expect(
			within(menu).getByRole("switch", {
				name: /Run in background/i,
			}),
		).toHaveAttribute("aria-checked", "true");
		fireEvent.keyDown(menu, { key: "Escape" });

		maximized = true;
		fireEvent.resize(window);
		const restoreFromMax = await within(titleBar).findByRole("button", {
			name: "Restore window",
		});
		fireEvent.click(restoreFromMax);

		maximized = false;
		fullscreen = true;
		fireEvent.resize(window);
		const restoreFromFullscreen = await within(titleBar).findByRole("button", {
			name: "Restore window",
		});
		fireEvent.click(restoreFromFullscreen);

		await waitFor(() =>
			expect(windowCommands).toEqual([
				["plugin:window|toggle_maximize", { label: "main" }],
				["plugin:window|set_fullscreen", { label: "main", value: false }],
			]),
		);
	});

	it("hides the background execution control outside the desktop runtime", async () => {
		renderApp();
		await screen.findByText("Detection unavailable outside the desktop app");
		fireEvent.click(screen.getByRole("button", { name: "Settings" }));
		const menu = await screen.findByRole("dialog", { name: "Settings" });
		expect(
			within(menu).getByRole("button", { name: /Theme/i }),
		).toBeInTheDocument();
		expect(
			within(menu).queryByRole("switch", {
				name: /Run in background/i,
			}),
		).not.toBeInTheDocument();
		expect(
			within(menu).queryByRole("button", {
				name: /Tray shortcut/i,
			}),
		).not.toBeInTheDocument();
	});

	it("toggles minimize-to-tray preference via Tauri IPC in desktop mode", async () => {
		let minimizeToTray = true;
		let trayShortcut: string | null = null;
		const setCalls: unknown[] = [];
		mockWindows("main");
		mockIPC((cmd, args) => {
			if (cmd === "get_app_preferences") {
				return { minimizeToTray, trayShortcut };
			}
			if (cmd === "set_app_preferences") {
				setCalls.push(args);
				const payload = args as {
					preferences: { minimizeToTray: boolean; trayShortcut: string | null };
				};
				minimizeToTray = payload.preferences.minimizeToTray;
				trayShortcut = payload.preferences.trayShortcut;
				return { minimizeToTray, trayShortcut };
			}
			return [];
		});
		renderApp();

		fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
		fireEvent.click(screen.getByRole("button", { name: "Desktop" }));
		const toggle = await screen.findByRole("switch", {
			name: /Run in background/i,
		});
		expect(toggle).toHaveAttribute("aria-checked", "true");

		fireEvent.click(toggle);

		await waitFor(() =>
			expect(
				screen.getByRole("switch", { name: /Run in background/i }),
			).toHaveAttribute("aria-checked", "false"),
		);
		expect(setCalls).toEqual([
			{
				preferences: {
					minimizeToTray: false,
					quotaRefreshIntervalMins: 3,
					trayShortcut: null,
					launchOnStartup: true,
				},
			},
		]);
	});

	it("configures, triggers, and clears the tray menu shortcut from the preferences dialog", async () => {
		let minimizeToTray = true;
		let trayShortcut: string | null = null;
		const toggleCalls: string[] = [];
		mockWindows("main");
		mockIPC((cmd, args) => {
			if (cmd === "get_app_preferences") {
				return { minimizeToTray, trayShortcut };
			}
			if (cmd === "set_app_preferences") {
				const payload = args as {
					preferences: { minimizeToTray: boolean; trayShortcut: string | null };
				};
				minimizeToTray = payload.preferences.minimizeToTray;
				trayShortcut = payload.preferences.trayShortcut;
				return { minimizeToTray, trayShortcut };
			}
			if (cmd === "toggle_tray_menu") {
				toggleCalls.push(cmd);
				return null;
			}
			return [];
		});
		renderApp();

		fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
		fireEvent.click(screen.getByRole("button", { name: "Shortcuts" }));
		const shortcutItem = await screen.findByRole("button", {
			name: /Tray shortcut/i,
		});
		expect(within(shortcutItem).getByText("Not set")).toBeInTheDocument();
		fireEvent.click(shortcutItem);

		const recorder = await screen.findByRole("button", {
			name: "Shortcut recorder",
		});
		fireEvent.keyDown(recorder, { key: "a" });
		expect(await screen.findByRole("alert")).toHaveTextContent(
			"Include a modifier key",
		);

		fireEvent.keyDown(recorder, {
			key: "a",
			code: "KeyA",
			ctrlKey: true,
			shiftKey: true,
		});
		expect(screen.queryByRole("alert")).not.toBeInTheDocument();

		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() =>
			expect(
				screen.queryByRole("dialog", { name: "Tray menu shortcut" }),
			).not.toBeInTheDocument(),
		);
		expect(trayShortcut).toBe("Ctrl+Shift+A");

		// The tray shortcut is intentionally ignored while any dialog is
		// open (see shouldIgnoreTrayShortcut), so close Settings first.
		fireEvent.keyDown(document, { key: "Escape" });
		await waitFor(() =>
			expect(
				screen.queryByRole("dialog", { name: "Settings" }),
			).not.toBeInTheDocument(),
		);

		fireEvent.keyDown(window, {
			key: "a",
			code: "KeyA",
			ctrlKey: true,
			shiftKey: true,
		});
		await waitFor(() => expect(toggleCalls).toEqual(["toggle_tray_menu"]));

		fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
		fireEvent.click(screen.getByRole("button", { name: "Shortcuts" }));
		const updatedItem = await screen.findByRole("button", {
			name: /Tray shortcut/i,
		});
		expect(within(updatedItem).getByText("Ctrl+Shift+A")).toBeInTheDocument();
		fireEvent.click(updatedItem);

		fireEvent.click(await screen.findByRole("button", { name: "Clear" }));
		fireEvent.click(screen.getByRole("button", { name: "Save" }));
		await waitFor(() => expect(trayShortcut).toBeNull());
	});

	it("lists each supported agent once when no configurations are detected", async () => {
		mockIPC((cmd) => {
			if (cmd === "list_agents") {
				return [
					{
						kind: "claude-code",
						name: "Claude Code",
						detection: { status: "missing" },
					},
					{
						kind: "codex",
						name: "Codex",
						detection: { status: "missing" },
					},
					{
						kind: "antigravity",
						name: "Antigravity",
						detection: { status: "missing" },
					},
				];
			}
			return null;
		});

		renderApp();
		const table = await screen.findByRole("table", { name: "Agent inventory" });
		expect(within(table).getAllByRole("row").slice(1)).toHaveLength(3);
		for (const name of ["Claude Code", "Codex", "Antigravity"]) {
			expect(screen.getAllByText(name, { exact: true })).toHaveLength(1);
		}
		expect(within(table).getAllByText("Not detected")).toHaveLength(3);
		expect(
			screen.getByText("0 of 3 configurations detected"),
		).toBeInTheDocument();
	});

	it("clears an unmatched query without changing the detection count", async () => {
		mockIPC((cmd) => {
			if (cmd === "list_agents") {
				return [
					{
						kind: "claude-code",
						name: "Claude Code",
						detection: { status: "missing" },
					},
					{
						kind: "codex",
						name: "Codex",
						detection: { status: "missing" },
					},
					{
						kind: "antigravity",
						name: "Antigravity",
						detection: { status: "missing" },
					},
				];
			}
			return null;
		});

		renderApp();
		const search = await screen.findByRole("searchbox", {
			name: "Search by agent or path",
		});
		fireEvent.change(search, { target: { value: "unmatched" } });
		expect(
			screen.getByText("No agents match your filters."),
		).toBeInTheDocument();
		expect(
			screen.getByText("0 of 3 configurations detected · 0 matching"),
		).toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Clear filters" }));
		expect(search).toHaveValue("");
		expect(
			within(screen.getByRole("table", { name: "Agent inventory" }))
				.getAllByRole("row")
				.slice(1),
		).toHaveLength(3);
	});

	it("renders detected agents and config paths when running inside Tauri IPC", async () => {
		mockIPC((cmd) => {
			if (cmd === "list_agents") {
				return [
					{
						kind: "claude-code",
						name: "Claude Code",
						detection: { status: "detected", path: "/home/dev/.claude" },
					},
					{
						kind: "codex",
						name: "Codex",
						detection: { status: "missing" },
					},
					{
						kind: "antigravity",
						name: "Antigravity",
						detection: {
							status: "detected",
							path: "/home/dev/.gemini/antigravity",
						},
					},
				];
			}
			return null;
		});

		renderApp();

		expect(await screen.findAllByText("/home/dev/.claude")).not.toHaveLength(0);
		expect(
			screen.getAllByText("/home/dev/.gemini/antigravity"),
		).not.toHaveLength(0);

		const table = screen.getByRole("table", { name: "Agent inventory" });
		expect(within(table).getAllByText("Detected")).toHaveLength(2);
		expect(within(table).getAllByText("Not detected")).toHaveLength(1);
		expect(
			screen.getByText("2 of 3 configurations detected"),
		).toBeInTheDocument();
		fireEvent.change(screen.getByRole("searchbox"), {
			target: { value: "/home/dev/.claude" },
		});
		expect(within(table).getAllByRole("row").slice(1)).toHaveLength(1);
		expect(within(table).getByText("Claude Code")).toBeInTheDocument();
	});

	it("retries the first failed detection without presenting it as zero detections", async () => {
		let fail = true;
		mockIPC((command) => {
			if (command === "list_ssh_environments") return [];
			if (command === "get_app_preferences") return { minimizeToTray: true };
			if (fail) throw { NotFound: { target: "user home directory" } };
			return [
				{
					kind: "codex",
					name: "Codex",
					detection: { status: "missing" },
				},
			];
		});
		renderApp();
		expect(await screen.findByRole("alert")).toHaveTextContent(
			"Could not check local configuration folders",
		);
		expect(
			screen.queryByText(/configurations detected/),
		).not.toBeInTheDocument();
		fail = false;
		fireEvent.click(screen.getByRole("button", { name: "Try again" }));
		expect(await screen.findByText("Codex")).toBeInTheDocument();
	});

	it("keeps previous results during and after an unsuccessful refresh", async () => {
		let rejectRefresh: (reason: unknown) => void = () => {};
		const refresh = new Promise((_resolve, reject) => {
			rejectRefresh = reject;
		});
		let firstCall = true;
		mockIPC((command) => {
			if (command === "list_ssh_environments") return [];
			if (command === "get_app_preferences") return { minimizeToTray: true };
			if (command === "get_claude_switcher_state") {
				return {
					accounts: [],
					activeAccountId: null,
					sshImport: false,
					lastSwitchAt: null,
					desktopRunning: false,
					persistFailed: false,
				};
			}
			if (command !== "list_agents") return null;
			if (!firstCall) return refresh;
			firstCall = false;
			return [
				{
					kind: "codex",
					name: "Codex",
					detection: { status: "detected", path: "/home/dev/.codex" },
				},
			];
		});
		renderApp();
		expect(await screen.findByText("/home/dev/.codex")).toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
		expect(
			await screen.findByRole("button", { name: "Refreshing…" }),
		).toBeDisabled();
		expect(screen.getByText("/home/dev/.codex")).toBeInTheDocument();
		rejectRefresh("Detection failed");
		expect(await screen.findByRole("alert")).toHaveTextContent(
			"Could not refresh. Showing previous results.",
		);
		expect(screen.getByText("/home/dev/.codex")).toBeInTheDocument();
	});
});

describe("CodeEditor", () => {
	it("mounts CodeMirror editor with initial content", () => {
		render(<CodeEditor value='{"ok": true}' language="json" />);
		expect(screen.getByLabelText("Configuration editor")).toBeInTheDocument();
	});
});

describe("secret masking", () => {
	it("hides a UTF-8 secret without changing the editor value", () => {
		const onChange = vi.fn();
		render(
			<CodeEditor
				value={"é secret"}
				secretSpans={[{ startByte: 3, endByte: 9, kind: "token" }]}
				onChange={onChange}
			/>,
		);
		expect(screen.queryByText("secret")).not.toBeInTheDocument();
		expect(screen.getByText("••••••")).toBeInTheDocument();
		expect(onChange).not.toHaveBeenCalled();
	});
});
