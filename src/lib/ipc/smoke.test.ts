import { describe, expect, it } from "vitest";
import { reportSmokeReady } from "./smoke";

describe("reportSmokeReady", () => {
	it("does nothing outside the desktop runtime", async () => {
		await expect(reportSmokeReady()).resolves.toBeUndefined();
	});
});
