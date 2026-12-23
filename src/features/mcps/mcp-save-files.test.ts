import { beforeEach, describe, expect, it, vi } from "vitest";
import { PartialSaveError, saveDestinationFiles } from "./mcp-save-files";

const { save, read } = vi.hoisted(() => ({ save: vi.fn(), read: vi.fn() }));
vi.mock("@/lib/ipc/configs", () => ({
	configs: { read, message: String },
	isExternalConflict: () => false,
	structuredConfigs: { save },
}));

const server = (name: string) => ({
	name,
	transport: "stdio" as const,
	command: "run",
	env: [],
	enabled: false,
});

const request = {
	destination: {
		id: "claude",
		agent: "claude-code" as const,
		agentName: "Claude Code",
		scope: "global" as const,
		path: "/mcp.json",
		format: "json" as const,
		exists: true,
		content: "{}",
		sha256: "a",
		servers: [server("old")],
		unsupported: [],
		error: "",
		denyFile: {
			path: "/settings.json",
			content: "{}",
			sha256: "b",
			denied: [{ serverName: "old" }],
		},
	},
	servers: [server("new")],
};

const deniedNames = (call: number) =>
	save.mock.calls[call]?.[0].settingsPatch.deniedMcpServers.map(
		(item: { serverName: string }) => item.serverName,
	);

beforeEach(() => {
	vi.resetAllMocks();
	read.mockResolvedValue({ content: "{}", sha256: "c" });
});

describe("renaming a disabled server", () => {
	it("denies both names until the MCP file is written", async () => {
		await saveDestinationFiles(request);
		expect(save.mock.calls.map((call) => call[0].path)).toEqual([
			"/settings.json",
			"/mcp.json",
			"/settings.json",
		]);
		expect(deniedNames(0)).toEqual(["old", "new"]);
		expect(deniedNames(2)).toEqual(["new"]);
		expect(save.mock.calls[2]?.[0].expectedSha256).toBe("c");
	});

	it("keeps the old name denied and says what was written on failure", async () => {
		save.mockResolvedValueOnce({}).mockRejectedValueOnce("ExternalConflict");
		const error = await saveDestinationFiles(request).catch((err) => err);
		expect(error).toBeInstanceOf(PartialSaveError);
		expect(error.written).toEqual(["/settings.json"]);
		expect(save).toHaveBeenCalledTimes(2);
		expect(deniedNames(0)).toContain("old");
	});
});

describe("shared project settings.json", () => {
	const shared = {
		path: "/shared/settings.json",
		content: "{}",
		sha256: "l",
		denied: [{ serverName: "old" }],
	};
	const destination = {
		...request.destination,
		denyFile: { ...request.destination.denyFile, denied: [] },
		sharedDenyFile: shared,
	};

	it("releases a server it denies when the server is turned on", async () => {
		await saveDestinationFiles({
			destination,
			servers: [{ ...server("old"), enabled: true }],
		});
		expect(save).toHaveBeenCalledTimes(1);
		expect(save.mock.calls[0]?.[0]).toMatchObject({
			path: "/shared/settings.json",
			settingsRemove: ["deniedMcpServers"],
		});
	});

	it("is not repeated in the local settings file", async () => {
		await saveDestinationFiles({
			destination,
			servers: [{ ...server("old"), command: "other" }],
		});
		expect(save.mock.calls.map((call) => call[0].path)).toEqual(["/mcp.json"]);
	});
});
