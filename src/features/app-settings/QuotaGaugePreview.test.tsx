import { cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { QuotaGaugePreview } from "./QuotaGaugePreview";

afterEach(() => {
	cleanup();
	localStorage.clear();
});

describe("QuotaGaugePreview", () => {
	it("renders one section per provider with its gauge variants", () => {
		render(<QuotaGaugePreview />);

		for (const title of ["Claude", "Codex", "Platon", "Meta", "OpenRouter"]) {
			expect(screen.getByRole("region", { name: title })).toBeInTheDocument();
		}

		const claude = screen.getByRole("region", { name: "Claude" });
		expect(within(claude).getAllByRole("img")).toHaveLength(6);
		expect(within(claude).getByText("Weekly bottleneck")).toBeInTheDocument();

		for (const title of ["Codex", "Platon", "Meta"]) {
			const section = screen.getByRole("region", { name: title });
			expect(within(section).getAllByRole("img")).toHaveLength(5);
		}

		const openRouter = screen.getByRole("region", { name: "OpenRouter" });
		expect(within(openRouter).getAllByRole("img")).toHaveLength(4);
	});

	it("shows the bottleneck exclamation only in the Claude bottleneck cell", () => {
		render(<QuotaGaugePreview />);

		const claude = screen.getByRole("region", { name: "Claude" });
		const marks = within(claude).getAllByText("!");
		expect(marks).toHaveLength(1);
	});

	it("highlights each provider's named limit windows and roles", () => {
		render(<QuotaGaugePreview />);

		const platon = screen.getByRole("region", { name: "Platon" });
		expect(within(platon).getAllByText("Auto").length).toBeGreaterThanOrEqual(
			1,
		);
		expect(within(platon).getAllByText("Named").length).toBeGreaterThanOrEqual(
			1,
		);
		expect(within(platon).getAllByText("outer ring")).toHaveLength(1);
		expect(within(platon).getAllByText("inner fill")).toHaveLength(1);

		const openRouter = screen.getByRole("region", { name: "OpenRouter" });
		expect(
			within(openRouter).getAllByText("Limit").length,
		).toBeGreaterThanOrEqual(1);
		expect(
			within(openRouter).queryByText("inner fill"),
		).not.toBeInTheDocument();
	});

	it("shows the shared limit-tier legend", () => {
		render(<QuotaGaugePreview />);

		expect(screen.getByText("Limit tiers")).toBeInTheDocument();
		expect(screen.getByText("Below 75% used")).toBeInTheDocument();
		expect(screen.getByText(/90%\+ used/)).toBeInTheDocument();
	});

	it("colors each cell's percentages by tier", () => {
		const { container } = render(<QuotaGaugePreview />);

		const critical = container.querySelectorAll(".text-destructive");
		expect(critical.length).toBeGreaterThan(0);
		const normal = container.querySelectorAll(".text-success-foreground");
		expect(normal.length).toBeGreaterThan(0);
	});

	it("includes an offline (dashed, no-data) variant per provider", () => {
		const { container } = render(<QuotaGaugePreview />);

		const offlineTracks = container.querySelectorAll(
			'[data-quota="5h-track"][stroke-dasharray="10 8"]',
		);
		expect(offlineTracks.length).toBeGreaterThanOrEqual(5);
	});
});
