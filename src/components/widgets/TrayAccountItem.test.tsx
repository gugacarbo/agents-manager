import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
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
		isHovered?: boolean;
		switchProps?: Parameters<typeof TrayAccountItem>[0]["switchProps"];
	} = {},
) {
	return render(
		<TrayAccountItem
			data={data}
			service={overrides.service ?? "platon"}
			nowMs={NOW_MS}
			isHovered={overrides.isHovered ?? false}
			showSwitchAction={overrides.switchProps !== undefined}
			switchProps={overrides.switchProps}
		/>,
	);
}

describe("TrayAccountItem", () => {
	it("renders the Claude-style card: badge, name, email and quota rows", () => {
		renderItem({
			id: "acct-1",
			label: "Gustavo",
			email: "guga@example.com",
			plan: "pro",
			active: true,
			windows: [
				{ label: "5h", used: 0, resetAt: null },
				{
					label: "7d",
					hoverLabel: "week",
					used: 95,
					resetAt: "2026-12-02T16:04:00Z",
					includeDateInHover: true,
				},
			],
		});

		expect(screen.getByText("Pro")).toBeInTheDocument();
		expect(screen.getByText("Gustavo")).toBeInTheDocument();
		expect(screen.getByText("guga@example.com")).toHaveAttribute(
			"title",
			"guga@example.com",
		);
		expect(screen.getByText("5h")).toBeInTheDocument();
		expect(screen.getByText("0%")).toBeInTheDocument();
		expect(screen.getByText("95%")).toBeInTheDocument();
		expect(screen.getByText("27h 4min")).toBeVisible();
		// Hover-only detail carries the reset clock (local time).
		expect(screen.getByText(/week 95% - reset/)).toBeInTheDocument();
		// No "used" suffix, matching the Claude tray card.
		expect(screen.queryByText(/used/i)).not.toBeInTheDocument();
	});

	it("uses N/A and em dash for unavailable quota values", () => {
		renderItem({
			id: "acct-2",
			label: "No quota",
			plan: null,
			windows: [{ label: "7d", used: null, resetAt: null }],
		});

		expect(screen.getAllByText("N/A")).toHaveLength(1);
		expect(screen.getByText("—")).toBeInTheDocument();
		expect(screen.getByText("7d N/A")).toBeInTheDocument();
		// Unavailable quota must not masquerade as 0% on a progressbar.
		expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
	});

	it("renders switching and stale states", () => {
		const onSwitch = vi.fn();
		renderItem(
			{
				id: "acct-3",
				label: "Work",
				email: "work@example.com",
				plan: "max",
				windows: [{ label: "7d", used: 10, resetAt: null }],
			},
			{
				switchProps: {
					isSwitching: true,
					isConfirmingSwitch: false,
					confirmPrompt: "Close Claude Desktop and switch to Work?",
					confirmActionLabel: "Close & switch",
					onSwitch,
					onConfirmSwitch: vi.fn(),
					onCancelSwitch: vi.fn(),
				},
			},
		);

		fireEvent.click(screen.getByRole("button", { name: "Switch to Work" }));
		expect(onSwitch).toHaveBeenCalledWith("acct-3");
	});

	it("pins the account to the primary tray icon without triggering account switch", () => {
		const onSwitch = vi.fn();
		const onSelectPrimaryTray = vi.fn();
		render(
			<TrayAccountItem
				data={{
					id: "acct-4",
					label: "Work",
					email: "work@example.com",
					plan: "max",
					windows: [{ label: "5h", used: 20, resetAt: null }],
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
			/>,
		);

		fireEvent.click(
			screen.getByRole("button", { name: "Show Work in tray icon" }),
		);
		expect(onSelectPrimaryTray).toHaveBeenCalledTimes(1);
		expect(onSwitch).not.toHaveBeenCalled();
	});
});
