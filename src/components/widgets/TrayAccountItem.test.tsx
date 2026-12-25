import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { type TrayAccountData, TrayAccountItem } from "./TrayAccountItem";

afterEach(() => {
	cleanup();
	vi.clearAllMocks();
});

const NOW_MS = Date.parse("2026-12-01T13:00:00Z");

function renderItem(
	data: TrayAccountData,
	overrides: {
		service?: "claude" | "codex" | "platon";
		switchProps?: Parameters<typeof TrayAccountItem>[0]["switchProps"];
	} = {},
) {
	return render(
		<TooltipProvider>
			<TrayAccountItem
				data={data}
				service={overrides.service ?? "platon"}
				nowMs={NOW_MS}
				showSwitchAction={overrides.switchProps !== undefined}
				switchProps={overrides.switchProps}
			/>
		</TooltipProvider>,
	);
}

describe("TrayAccountItem", () => {
	it("renders the Claude-style card: badge, name, email and quota rows", async () => {
		renderItem({
			id: "acct-1",
			label: "Gustavo",
			email: "guga@example.com",
			plan: "pro",
			active: true,
			windows: [
				{ label: "5h session", used: 0, resetAt: null },
				{
					label: "7d week",
					used: 95,
					resetAt: "2026-12-02T16:04:00Z",
					includeDateInHover: true,
				},
			],
		});

		expect(screen.getByText("Pro")).toBeInTheDocument();
		expect(screen.getByText("Gustavo")).toBeInTheDocument();
		expect(screen.getByText("Active")).toBeInTheDocument();
		expect(screen.getByText("guga@example.com")).toHaveAttribute(
			"title",
			"guga@example.com",
		);
		expect(screen.getByText("5h session")).toBeInTheDocument();
		expect(screen.getByText("7d week")).toBeInTheDocument();
		expect(screen.getByText("0%")).toBeInTheDocument();
		expect(screen.getByText("95%")).toBeInTheDocument();
		expect(screen.getByText("27h 4min")).toBeVisible();
		// Detail is additive in the focus/hover tooltip, never replaces the bars or percent.
		const weeklyRow = screen.getByText("7d week").closest("button");
		expect(weeklyRow).not.toBeNull();
		if (weeklyRow) fireEvent.focus(weeklyRow);
		expect(await screen.findByText(/7d week 95% - reset/)).toBeInTheDocument();
		// No "used" suffix, matching the Claude tray card.
		expect(screen.queryByText(/used/i)).not.toBeInTheDocument();
	});

	it("uses readable unavailable rows without a 0% progressbar", () => {
		renderItem({
			id: "acct-2",
			label: "No quota",
			plan: null,
			windows: [{ label: "7d week", used: null, resetAt: null }],
		});

		expect(screen.getByText("7d week")).toBeInTheDocument();
		expect(
			screen.getByText("Quota unavailable — refresh to try again"),
		).toBeInTheDocument();
		// Unavailable quota must not masquerade as 0% on a progressbar.
		expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
	});

	it("shows a switch action, switching state, and explicit problem cause", () => {
		const onSwitch = vi.fn();
		renderItem(
			{
				id: "acct-3",
				label: "Work",
				email: "work@example.com",
				plan: "max",
				hasProblem: true,
				problemLabel: "Signed out. Add this account again.",
				windows: [{ label: "7d week", used: 10, resetAt: null }],
			},
			{
				switchProps: {
					isSwitching: false,
					isConfirmingSwitch: false,
					confirmPrompt: "Close Claude Desktop and switch to Work?",
					confirmActionLabel: "Close & switch",
					onSwitch,
					onConfirmSwitch: vi.fn(),
					onCancelSwitch: vi.fn(),
				},
			},
		);

		expect(
			screen.getByText("Signed out. Add this account again."),
		).toBeInTheDocument();
		expect(screen.queryByText("Attention")).not.toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Switch to Work" }));
		expect(onSwitch).toHaveBeenCalledWith("acct-3");
	});

	it("shows the switching status line and disables switch", () => {
		renderItem(
			{
				id: "acct-3b",
				label: "Work",
				plan: "max",
				windows: [{ label: "7d week", used: 10, resetAt: null }],
			},
			{
				switchProps: {
					isSwitching: true,
					isConfirmingSwitch: false,
					confirmPrompt: "Close Claude Desktop and switch to Work?",
					confirmActionLabel: "Close & switch",
					onSwitch: vi.fn(),
					onConfirmSwitch: vi.fn(),
					onCancelSwitch: vi.fn(),
				},
			},
		);

		expect(screen.getByText("Switching…")).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Switch to Work" }),
		).toBeDisabled();
	});

	it("pins the account to the primary tray icon with a visible state label", () => {
		const onSwitch = vi.fn();
		const onSelectPrimaryTray = vi.fn();
		render(
			<TooltipProvider>
				<TrayAccountItem
					data={{
						id: "acct-4",
						label: "Work",
						email: "work@example.com",
						plan: "max",
						windows: [{ label: "5h session", used: 20, resetAt: null }],
					}}
					service="claude"
					nowMs={NOW_MS}
					showSwitchAction
					onSelectPrimaryTray={onSelectPrimaryTray}
					switchProps={{
						isSwitching: false,
						isConfirmingSwitch: false,
						confirmPrompt: "Close Claude Desktop and switch to Work?",
						confirmActionLabel: "Close & switch",
						onSwitch,
						onConfirmSwitch: vi.fn(),
						onCancelSwitch: vi.fn(),
					}}
				/>
			</TooltipProvider>,
		);

		const pinButton = screen.getByRole("button", {
			name: "Show Work in tray icon",
		});
		expect(pinButton).toHaveTextContent("Pin");
		fireEvent.click(pinButton);
		expect(onSelectPrimaryTray).toHaveBeenCalledTimes(1);
		expect(onSwitch).not.toHaveBeenCalled();
	});
});
