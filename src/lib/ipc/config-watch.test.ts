import { beforeEach, describe, expect, it, vi } from "vitest";
import { unwatchConfigFile } from "./config-watch";

const unwatchCommandMock = vi.fn<(path: string) => Promise<unknown>>();

vi.mock("@/bindings/tauri", () => ({
	commands: {
		unwatchConfigFile: (path: string) => unwatchCommandMock(path),
	},
}));

describe("unwatchConfigFile", () => {
	beforeEach(() => {
		unwatchCommandMock.mockReset();
		unwatchCommandMock.mockResolvedValue(null);
	});

	it("forwards the path to the unwatch command", async () => {
		await unwatchConfigFile("/home/user/.claude/settings.json");

		expect(unwatchCommandMock).toHaveBeenCalledWith(
			"/home/user/.claude/settings.json",
		);
	});
});
