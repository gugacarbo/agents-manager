import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ProviderAccountCard } from "./ProviderAccountCard";

afterEach(() => {
	cleanup();
	vi.clearAllMocks();
});

describe("ProviderAccountCard", () => {
	it("renders title, subtitle, favorite and actions like the Claude card", () => {
		const onRefresh = vi.fn();
		render(
			<ProviderAccountCard
				service="claude"
				actions={[
					{
						id: "refresh",
						label: "Refresh",
						ariaLabel: "Refresh quota for Gustavo",
						onClick: onRefresh,
					},
				]}
				data={{
					favoriteId: "claude:acct-1",
					title: "Gustavo",
					subtitle: "guga@example.com",
					plan: "pro",
					active: true,
					quotas: <p>5h quota</p>,
					lastCheckedAt: "01/12/2026, 13:00:00",
				}}
			/>,
		);

		const card = screen.getByRole("article", { name: "Gustavo" });
		expect(card).toHaveTextContent("Pro");
		expect(card).toHaveTextContent("guga@example.com");
		expect(card).toHaveTextContent("5h quota");
		expect(card).toHaveTextContent("Last checked:");
		fireEvent.click(
			screen.getByRole("button", { name: "Refresh quota for Gustavo" }),
		);
		expect(onRefresh).toHaveBeenCalledTimes(1);
	});

	it("tones the status dot from planStatusReady, not the translated label", () => {
		const { rerender } = render(
			<ProviderAccountCard
				service="meta"
				actions={[]}
				data={{
					title: "person@example.com",
					plan: "Power Usage",
					planStatus: "Pronta",
					planStatusReady: true,
					quotas: <p>quota</p>,
				}}
			/>,
		);

		const readyBadge = screen.getByRole("img", { name: /Pronta/ });
		const readyDot = readyBadge.querySelector("span[aria-hidden='true']");
		expect(readyDot).toHaveClass("bg-primary");
		expect(readyDot).not.toHaveClass("bg-destructive");

		rerender(
			<ProviderAccountCard
				service="meta"
				actions={[]}
				data={{
					title: "person@example.com",
					plan: "Power Usage",
					planStatus: "Indisponível",
					planStatusReady: false,
					quotas: <p>quota</p>,
				}}
			/>,
		);

		const problemBadge = screen.getByRole("img", { name: /Indisponível/ });
		const problemDot = problemBadge.querySelector("span[aria-hidden='true']");
		expect(problemDot).toHaveClass("bg-destructive");
		expect(problemDot).not.toHaveClass("bg-primary");
	});

	it("suppresses subtitle when it repeats the title and hides favorite without favoriteId", () => {
		render(
			<ProviderAccountCard
				service="codex"
				actions={[]}
				data={{
					title: "same@example.com",
					subtitle: "same@example.com",
					plan: "Free",
					planStatus: "Ready",
					quotas: <p>30d quota</p>,
					stale: true,
					error: "Something failed",
				}}
			/>,
		);

		const card = screen.getByRole("article", { name: "same@example.com" });
		expect(card.querySelectorAll("p").length).toBeGreaterThan(0);
		expect(screen.getAllByText("same@example.com")).toHaveLength(1);
		expect(
			screen.queryByRole("button", {
				name: /Add same@example.com to favorites/,
			}),
		).not.toBeInTheDocument();
		expect(screen.getByText("Out of date")).toBeVisible();
		expect(screen.getByText("Something failed")).toBeVisible();
	});
});
