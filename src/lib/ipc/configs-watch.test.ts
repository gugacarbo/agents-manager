import { listen } from "@tauri-apps/api/event";
import { describe, expect, it, vi } from "vitest";
import { commands } from "@/bindings/tauri";
import { configs } from "./configs";

vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
vi.mock("@/bindings/tauri", () => ({
	commands: {
		watchConfigFile: vi.fn(async () => null),
		unwatchConfigFile: vi.fn(async () => null),
	},
}));

describe("configs.watch", () => {
	it("releases the backend watcher when the editor stops watching", async () => {
		const unlisten = vi.fn();
		vi.mocked(listen).mockResolvedValue(unlisten);

		const stop = await configs.watch("/home/u/.claude/settings.json", vi.fn());
		expect(commands.unwatchConfigFile).not.toHaveBeenCalled();
		stop();

		expect(unlisten).toHaveBeenCalledOnce();
		expect(commands.unwatchConfigFile).toHaveBeenCalledWith(
			"/home/u/.claude/settings.json",
		);
	});
});
