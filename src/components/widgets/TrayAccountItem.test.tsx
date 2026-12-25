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
		onSelectPrimaryTray?: () => void;
		isPrimaryTray?: boolean;
		isPinnedPrimary?: boolean;
	} = {},
) {
	return render(
		<TooltipProvider>
			<TrayAccountItem
				data={data}
				service={overrides.service ?? "platon"}
				nowMs={NOW_MS}
				isPrimaryTray={overrides.isPrimaryTray}
				isPinnedPrimary={overrides.isPinnedPrimary}
				onSelectPrimaryTray={overrides.onSelectPrimaryTray}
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

	it("shows the explicit problem cause and no switch action", () => {
		renderItem({
			id: "acct-3",
			label: "Work",
			email: "work@example.com",
			plan: "max",
			hasProblem: true,
			problemLabel: "Signed out. Add this account again.",
			windows: [{ label: "7d week", used: 10, resetAt: null }],
		});

		expect(
			screen.getByText("Signed out. Add this account again."),
		).toBeInTheDocument();
		expect(screen.queryByText("Attention")).not.toBeInTheDocument();
		expect(
			screen.queryByRole("button", { name: "Switch to Work" }),
		).not.toBeInTheDocument();
		expect(screen.queryByText("Switch")).not.toBeInTheDocument();
	});

	it("pins the account to the primary tray icon from the name row", () => {
		const onSelectPrimaryTray = vi.fn();
		renderItem(
			{
				id: "acct-4",
				label: "Work",
				email: "work@example.com",
				plan: "max",
				windows: [{ label: "5h session", used: 20, resetAt: null }],
			},
			{ service: "claude", onSelectPrimaryTray },
		);

		const pinButton = screen.getByRole("button", {
			name: "Pin Work in tray icon",
		});
		expect(pinButton).toHaveTextContent("Pin");
		const email = screen.getByText("work@example.com");
		expect(
			pinButton.compareDocumentPosition(email) &
				Node.DOCUMENT_POSITION_FOLLOWING,
		).toBeTruthy();
		expect(
			screen.queryByRole("button", { name: "Switch to Work" }),
		).not.toBeInTheDocument();
		fireEvent.click(pinButton);
		expect(onSelectPrimaryTray).toHaveBeenCalledTimes(1);
	});
});
