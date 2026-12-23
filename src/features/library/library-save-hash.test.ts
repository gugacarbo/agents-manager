import { describe, expect, it, vi } from "vitest";
import { library } from "@/lib/ipc/library";

const { saveLibraryItem } = vi.hoisted(() => ({ saveLibraryItem: vi.fn() }));
vi.mock("@/bindings/tauri", () => ({ commands: { saveLibraryItem } }));

describe("library.save", () => {
	it("sends the hash of the content the edit started from", async () => {
		await library
			.save({
				itemId: "a",
				category: "rules",
				name: "a",
				content: "new",
				baseContent: "abc",
			})
			.catch(() => {});

		expect(saveLibraryItem).toHaveBeenCalledWith({
			itemId: "a",
			category: "rules",
			name: "a",
			content: "new",
			expectedSha256:
				"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
		});
	});
});
