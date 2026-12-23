import { describe, expect, it, vi } from "vitest";
import { library } from "@/lib/ipc/library";

const { deleteLibraryItem } = vi.hoisted(() => ({
	deleteLibraryItem: vi.fn(),
}));
vi.mock("@/bindings/tauri", () => ({ commands: { deleteLibraryItem } }));

describe("library.delete", () => {
	it("sends the hash of the content the user was shown", async () => {
		await library.delete("a", "abc").catch(() => {});

		expect(deleteLibraryItem).toHaveBeenCalledWith(
			"a",
			"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
		);
	});
});
