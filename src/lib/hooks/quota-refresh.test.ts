import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
	type AppPreferences,
	updateAppPreferences,
} from "@/lib/ipc/preferences";
import {
	QUOTA_REFRESH_DEFAULT_MINUTES,
	quotaRefetchInterval,
	setQuotaRefreshInterval,
} from "./quota-refresh";

vi.mock("@/lib/ipc/preferences", () => ({
	updateAppPreferences: vi.fn(),
}));

const key = "agents-manager-quota-refresh-interval";

const basePreferences: AppPreferences = {
	minimizeToTray: true,
	trayShortcut: null,
	launchOnStartup: true,
	quotaRefreshIntervalMins: 3,
};

beforeEach(() => {
	vi.mocked(updateAppPreferences).mockImplementation(async (mutate) =>
		mutate(basePreferences),
	);
});

afterEach(() => {
	vi.resetAllMocks();
	localStorage.removeItem(key);
});

describe("quota refresh interval", () => {
	it("defaults to 3 minutes when nothing is stored", () => {
		expect(quotaRefetchInterval(QUOTA_REFRESH_DEFAULT_MINUTES)).toBe(180_000);
	});

	it("clamps persisted values into the 1-120 minute range", async () => {
		localStorage.setItem(key, "0");
		await setQuotaRefreshInterval(Number(localStorage.getItem(key)));
		expect(localStorage.getItem(key)).toBe("1");

		await setQuotaRefreshInterval(999);
		expect(localStorage.getItem(key)).toBe("120");
	});

	it("stores the off state distinctly from any minute value", async () => {
		await setQuotaRefreshInterval(null);
		expect(localStorage.getItem(key)).toBe("off");
		expect(quotaRefetchInterval(null)).toBe(false);
	});

	it("updates the TanStack cache writer with the saved preferences on success", async () => {
		const onPersisted = vi.fn();
		await setQuotaRefreshInterval(7, onPersisted);
		expect(onPersisted).toHaveBeenCalledWith({
			...basePreferences,
			quotaRefreshIntervalMins: 7,
		});
	});

	it("rolls back the localStorage mirror and rejects when persistence fails", async () => {
		await setQuotaRefreshInterval(5);
		expect(localStorage.getItem(key)).toBe("5");

		vi.mocked(updateAppPreferences).mockRejectedValueOnce(
			new Error("ipc failed"),
		);
		await expect(setQuotaRefreshInterval(null)).rejects.toThrow("ipc failed");
		expect(localStorage.getItem(key)).toBe("5");
	});

	it("serializes rapid writes so they cannot land out of order", async () => {
		let releaseFirst: (() => void) | undefined;
		const firstGate = new Promise<void>((resolve) => {
			releaseFirst = resolve;
		});
		const calls: Array<number | null> = [];
		vi.mocked(updateAppPreferences).mockImplementation(async (mutate) => {
			const next = mutate(basePreferences);
			calls.push(next.quotaRefreshIntervalMins);
			if (calls.length === 1) {
				await firstGate;
			}
			return next;
		});

		const first = setQuotaRefreshInterval(10);
		const second = setQuotaRefreshInterval(20);
		// The second write must wait for the first to finish.
		await vi.waitFor(() => expect(calls).toEqual([10]));
		releaseFirst?.();
		await Promise.all([first, second]);
		expect(calls).toEqual([10, 20]);
		expect(localStorage.getItem(key)).toBe("20");
	});
});
