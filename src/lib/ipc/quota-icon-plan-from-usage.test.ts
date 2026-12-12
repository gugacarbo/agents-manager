import { describe, expect, it } from "vitest";
import {
	NO_BOTTLENECK,
	primaryWindow,
	quotaIconPlanFromUsage,
	quotaIconPlanFromWindows,
	secondaryWindow,
	unassignedWindow,
} from "./quota-icon-plan-from-usage";

describe("quotaIconPlanFromUsage (mirror of Rust from_usage)", () => {
	it("50% primary grows the outer ring linearly", () => {
		const plan = quotaIconPlanFromUsage(50, 0, false);
		expect(plan.outerPct).toBeCloseTo(50);
		expect(plan.outerTone).toBe("normal");
	});

	it("60% primary follows the piecewise growth", () => {
		const plan = quotaIconPlanFromUsage(60, 0, false);
		expect(plan.outerPct).toBeCloseTo(400 / 6);
	});

	it("75% primary fills the ring and turns critical", () => {
		const plan = quotaIconPlanFromUsage(75, 0, false);
		expect(plan.outerPct).toBeCloseTo(100);
		expect(plan.outerTone).toBe("critical");
		expect(plan.outerTrackTone).toBe("critical");
	});

	it("100% primary drains the ring to zero", () => {
		const plan = quotaIconPlanFromUsage(100, 15, false);
		expect(plan.offline).toBe(false);
		expect(plan.outerPct).toBe(0);
	});

	it("no data yields the offline plan", () => {
		const plan = quotaIconPlanFromUsage(null, null, false);
		expect(plan.offline).toBe(true);
		expect(plan.outerTone).toBe("offline");
	});

	it("weekly bottleneck shows the remaining secondary budget with '!'", () => {
		const plan = quotaIconPlanFromUsage(35, 92, true);
		expect(plan.showExclamation).toBe(true);
		expect(plan.outerPct).toBeCloseTo((8 / 15) * 100);
		expect(plan.outerTrackTone).toBe("bottleneck");
		expect(plan.innerPct).toBe(0);
	});

	it("custom thresholds move tone and drain per window (mirror of Rust)", () => {
		const thresholds = {
			ringWarningPct: 60,
			ringCriticalPct: 85,
			fillWarningPct: 75,
			fillCriticalPct: 90,
		};
		// Ring at 70%: still growing, already warning; completes at 85%.
		const ring = quotaIconPlanFromUsage(70, 0, false, thresholds);
		expect(ring.outerTone).toBe("warning");
		expect(ring.outerPct).toBeGreaterThan(50);
		expect(ring.outerPct).toBeLessThan(100);

		const drained = quotaIconPlanFromUsage(85, 90, false, thresholds);
		expect(drained.outerPct).toBeCloseTo(100);
		expect(drained.outerTone).toBe("critical");
		expect(drained.innerPct).toBeCloseTo(100);
		expect(drained.innerTone).toBe("critical");
	});
});

describe("quotaIconPlanFromWindows (mirror of Rust from_windows)", () => {
	it("empty window list yields the offline plan", () => {
		expect(quotaIconPlanFromWindows([], NO_BOTTLENECK).offline).toBe(true);
	});

	it("primary only shows the outer ring", () => {
		const plan = quotaIconPlanFromWindows([primaryWindow(50)], NO_BOTTLENECK);
		expect(plan.outerPct).toBeCloseTo(50);
		expect(plan.innerPct).toBe(0);
		expect(plan.innerTone).toBe("normal");
	});

	it("secondary only shows the inner fill", () => {
		const plan = quotaIconPlanFromWindows([secondaryWindow(45)], NO_BOTTLENECK);
		expect(plan.outerPct).toBe(0);
		expect(plan.innerPct).toBeCloseTo(50);
	});

	it("unassigned windows are ignored", () => {
		const plan = quotaIconPlanFromWindows(
			[unassignedWindow(90), primaryWindow(50)],
			NO_BOTTLENECK,
		);
		expect(plan.outerPct).toBeCloseTo(50);
		expect(plan.outerTone).toBe("normal");
	});

	it("duplicate secondary windows use the first", () => {
		const plan = quotaIconPlanFromWindows(
			[secondaryWindow(45), secondaryWindow(90)],
			NO_BOTTLENECK,
		);
		expect(plan.innerPct).toBeCloseTo(50);
		expect(plan.innerTone).toBe("normal");
	});

	it("secondary ceiling without a secondary window is ignored", () => {
		const plan = quotaIconPlanFromWindows([primaryWindow(50)], {
			kind: "secondaryCeiling",
			remainingPct: 15,
		});
		expect(plan.showExclamation).toBe(false);
		expect(plan.outerPct).toBeCloseTo(50);
	});
});
