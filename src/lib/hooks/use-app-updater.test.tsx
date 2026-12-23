import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useAppUpdater } from "./use-app-updater";

const updater = vi.hoisted(() => ({
	checkForAppUpdate: vi.fn(async () => null),
}));

vi.mock("@/lib/ipc/updater", async (importOriginal) => {
	const actual = await importOriginal<typeof import("@/lib/ipc/updater")>();
	return {
		...actual,
		checkForAppUpdate: updater.checkForAppUpdate,
		getAppVersion: vi.fn(async () => "1.0.0"),
	};
});

const SIX_HOURS_MS = 6 * 60 * 60_000;

function wrapper({ children }: { children: ReactNode }) {
	const client = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
	return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
}

afterEach(() => {
	cleanup();
	vi.useRealTimers();
	vi.clearAllMocks();
});

describe("useAppUpdater", () => {
	it("checks again periodically instead of once per process", async () => {
		vi.useFakeTimers();
		renderHook(() => useAppUpdater(true), { wrapper });
		await act(async () => {
			await vi.advanceTimersByTimeAsync(0);
		});
		expect(updater.checkForAppUpdate).toHaveBeenCalledTimes(1);

		await act(async () => {
			await vi.advanceTimersByTimeAsync(SIX_HOURS_MS);
		});
		expect(updater.checkForAppUpdate).toHaveBeenCalledTimes(2);
	});
});
