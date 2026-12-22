import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { QuotaIconPlan } from "@/lib/ipc/quota-icon-plan";
import { QuotaHexGauge } from "./QuotaHexGauge";

afterEach(() => {
	cleanup();
	vi.clearAllMocks();
});

const basePlan: QuotaIconPlan = {
	outerPct: 50,
	innerPct: 33,
	outerTone: "normal",
	outerTrackTone: "neutral",
	innerTone: "normal",
	innerTrackTone: "neutral",
	showExclamation: false,
	offline: false,
};

function quotaEl(container: HTMLElement, name: string): Element {
	const el = container.querySelector(`[data-quota="${name}"]`);
	if (!el) throw new Error(`missing data-quota="${name}"`);
	return el;
}

describe("QuotaHexGauge", () => {
	it("renders an img with the given label and maps outer/inner levels", () => {
		const { container } = render(
			<QuotaHexGauge
				plan={basePlan}
				label="Quota: 50% remaining, 33% weekly remaining."
			/>,
		);

		expect(
			screen.getByRole("img", {
				name: "Quota: 50% remaining, 33% weekly remaining.",
			}),
		).toBeInTheDocument();
		expect(quotaEl(container, "5h").getAttribute("stroke-dasharray")).toBe(
			"50 100",
		);
		expect(quotaEl(container, "5h")).toHaveAttribute("stroke-linecap", "round");
		// Inner fill: y = 81 - innerPct * 0.62, height = innerPct * 0.62.
		const inner = quotaEl(container, "7d");
		expect(Number(inner.getAttribute("height"))).toBeCloseTo(33 * 0.62);
		expect(Number(inner.getAttribute("y"))).toBeCloseTo(81 - 33 * 0.62);
	});

	it("paints the default palette through the semantic tone classes", () => {
		const { container } = render(
			<QuotaHexGauge plan={basePlan} label="Quota" />,
		);
		expect(quotaEl(container, "5h")).toHaveAttribute("stroke", "currentColor");
		expect(quotaEl(container, "7d")).toHaveAttribute("fill", "currentColor");
	});

	it("uses dashed track and zeroed levels when offline", () => {
		const { container } = render(
			<QuotaHexGauge
				plan={{
					...basePlan,
					outerPct: 0,
					innerPct: 0,
					outerTone: "offline",
					outerTrackTone: "offline",
					innerTone: "offline",
					innerTrackTone: "offline",
					offline: true,
				}}
				label="Quota unavailable while offline."
			/>,
		);

		expect(
			quotaEl(container, "5h-track").getAttribute("stroke-dasharray"),
		).toBe("10 8");
		expect(quotaEl(container, "5h").getAttribute("stroke-dasharray")).toBe(
			"0 100",
		);
		expect(quotaEl(container, "5h")).toHaveAttribute("visibility", "hidden");
		expect(Number(quotaEl(container, "7d").getAttribute("height"))).toBe(0);
	});

	it("shows the exclamation in the bottleneck state", () => {
		const { container } = render(
			<QuotaHexGauge
				plan={{
					outerPct: 53,
					innerPct: 0,
					outerTone: "critical",
					outerTrackTone: "bottleneck",
					innerTone: "critical",
					innerTrackTone: "bottleneck",
					showExclamation: true,
					offline: false,
				}}
				label="Quota bottleneck: weekly budget nearly exhausted."
			/>,
		);

		expect(screen.getByText("!")).toBeInTheDocument();
		expect(quotaEl(container, "5h").getAttribute("stroke-dasharray")).toBe(
			"53 100",
		);
	});
});
