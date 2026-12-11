import { afterEach, describe, expect, it } from "vitest";
import {
	QUOTA_REFRESH_DEFAULT_MINUTES,
	quotaRefetchInterval,
	setQuotaRefreshInterval,
} from "./quota-refresh";

const key = "agents-manager-quota-refresh-interval";

afterEach(() => {
	localStorage.removeItem(key);
});

describe("quota refresh interval", () => {
	it("defaults to 3 minutes when nothing is stored", () => {
		expect(quotaRefetchInterval(QUOTA_REFRESH_DEFAULT_MINUTES)).toBe(180_000);
	});

	it("clamps persisted values into the 1-120 minute range", () => {
		localStorage.setItem(key, "0");
		setQuotaRefreshInterval(Number(localStorage.getItem(key)));
		expect(localStorage.getItem(key)).toBe("1");

		setQuotaRefreshInterval(999);
		expect(localStorage.getItem(key)).toBe("120");
	});

	it("stores the off state distinctly from any minute value", () => {
		setQuotaRefreshInterval(null);
		expect(localStorage.getItem(key)).toBe("off");
		expect(quotaRefetchInterval(null)).toBe(false);
	});
});
