import { listen } from "@tauri-apps/api/event";
import { describe, expect, it, vi } from "vitest";
import { listenProviderAccountsChanged } from "./provider-accounts";

vi.mock("@tauri-apps/api/event", () => ({
	listen: vi.fn(async () => vi.fn()),
}));
vi.mock("./agents", () => ({ isTauriRuntime: () => true }));

describe("listenProviderAccountsChanged", () => {
	it("forwards only known providers", async () => {
		const onChange = vi.fn();
		await listenProviderAccountsChanged(onChange);

		const [event, handler] = vi.mocked(listen).mock.calls[0] ?? [];
		expect(event).toBe("provider-accounts-changed");
		handler?.({ event: "", id: 0, payload: { provider: "meta" } });
		handler?.({ event: "", id: 1, payload: { provider: "unknown" } });

		expect(onChange.mock.calls).toEqual([["meta"]]);
	});
});
