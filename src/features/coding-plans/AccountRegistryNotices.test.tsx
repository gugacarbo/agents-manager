import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AccountRegistryNotices } from "./AccountRegistryNotices";

const ipc = vi.hoisted(() => ({ get: vi.fn(), dismiss: vi.fn() }));

vi.mock("@/lib/ipc/account-notices", () => ({
	accountRegistryNoticesQueryKey: ["account-registry-notices"],
	getAccountRegistryNotices: ipc.get,
	dismissAccountRegistryNotice: ipc.dismiss,
}));

afterEach(cleanup);

describe("AccountRegistryNotices", () => {
	it("names the provider and kept file, and hides it once dismissed", async () => {
		const notice = {
			provider: "meta",
			fileName: "accounts.corrupt-1.json",
			path: "/data/meta-accounts/accounts.corrupt-1.json",
		};
		ipc.get.mockResolvedValueOnce([notice]).mockResolvedValue([]);
		ipc.dismiss.mockResolvedValue(undefined);
		render(
			<QueryClientProvider client={new QueryClient()}>
				<AccountRegistryNotices />
			</QueryClientProvider>,
		);

		expect(await screen.findByText(/Meta account list/)).toBeTruthy();
		expect(screen.getByText(new RegExp(notice.path))).toBeTruthy();
		fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));

		await waitFor(() =>
			expect(screen.queryByText(/Meta account list/)).toBeNull(),
		);
		expect(ipc.dismiss.mock.calls[0]?.[0]).toEqual(notice);
	});
});
