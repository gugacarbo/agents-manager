import { describe, expect, it } from "vitest";
import type { SystemMetricsHistoryPoint } from "@/lib/ipc/system-monitor-schema";
import { insertGapPoints } from "./system-monitor-charts";

const at = (timestampMs: number) =>
	({ timestampMs, cpuPercent: 10 }) as SystemMetricsHistoryPoint;

describe("insertGapPoints", () => {
	it("breaks the line across a period without samples", () => {
		const result = insertGapPoints([0, 5, 10, 500, 505].map(at));
		expect(result.map((point) => point.cpuPercent)).toEqual([
			10,
			10,
			10,
			null,
			10,
			10,
		]);
	});
});
