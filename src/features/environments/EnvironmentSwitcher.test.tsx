import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EnvironmentSwitcher } from "./EnvironmentSwitcher";

function renderSwitcher(ui: ReactElement) {
	const client = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
	return render(
		<QueryClientProvider client={client}>{ui}</QueryClientProvider>,
	);
}

async function selectByLabel(label: string, optionName: string) {
	const trigger = screen.getByLabelText(label);
	fireEvent.keyDown(trigger, { key: "Enter" });
	fireEvent.click(await screen.findByRole("option", { name: optionName }));
}

const { api } = vi.hoisted(() => ({
	api: {
		list: vi.fn(),
		listAliases: vi.fn().mockResolvedValue({ aliases: [], warnings: [] }),
		inspect: vi.fn(),
		test: vi.fn(),
		save: vi.fn(),
		remove: vi.fn(),
		message: (e: unknown) => String(e),
	},
}));
vi.mock("@/lib/ipc/environments", async (original) => ({
	...(await original<typeof import("@/lib/ipc/environments")>()),
	environments: api,
}));
beforeEach(() => {
	api.listAliases.mockResolvedValue({ aliases: [], warnings: [] });
});
afterEach(() => {
	cleanup();
	vi.resetAllMocks();
});
describe("environment switcher", () => {
	it("suggests SSH aliases and permits selecting one", async () => {
		api.list.mockResolvedValue([]);
		api.listAliases.mockResolvedValue({
			aliases: ["dev-server", "staging"],
			warnings: [],
		});
		renderSwitcher(<EnvironmentSwitcher>{null}</EnvironmentSwitcher>);
		fireEvent.click(
			screen.getByRole("button", { name: "Add SSH environment" }),
		);
		const input = screen.getByRole("combobox", { name: "SSH alias" });
		await waitFor(() => expect(api.listAliases).toHaveBeenCalled());
		input.focus();
		fireEvent.change(input, { target: { value: "dev" } });
		fireEvent.keyDown(input, { key: "ArrowDown" });
		fireEvent.click(await screen.findByRole("option", { name: "dev-server" }));
		expect(input).toHaveValue("dev-server");
	});
	it("shows a non-blocking warning when discovery is partial", async () => {
		api.list.mockResolvedValue([]);
		api.listAliases.mockResolvedValue({
			aliases: ["dev-server"],
			warnings: ["Skipped ~/.ssh/big.conf: discovery limit"],
		});
		renderSwitcher(<EnvironmentSwitcher>{null}</EnvironmentSwitcher>);
		fireEvent.click(
			screen.getByRole("button", { name: "Add SSH environment" }),
		);
		expect(
			await screen.findByText(/Some SSH aliases may be missing/),
		).toBeInTheDocument();
		expect(screen.getByText(/discovery limit/)).toBeInTheDocument();
		// Non-blocking: partial aliases are still selectable.
		const input = screen.getByRole("combobox", { name: "SSH alias" });
		input.focus();
		fireEvent.change(input, { target: { value: "dev" } });
		fireEvent.keyDown(input, { key: "ArrowDown" });
		fireEvent.click(await screen.findByRole("option", { name: "dev-server" }));
		expect(input).toHaveValue("dev-server");
	});
	it("allows manual alias entry when discovery fails", async () => {
		api.list.mockResolvedValue([]);
		api.listAliases.mockRejectedValue(new Error("Cannot read SSH config"));
		renderSwitcher(<EnvironmentSwitcher>{null}</EnvironmentSwitcher>);
		fireEvent.click(
			screen.getByRole("button", { name: "Add SSH environment" }),
		);
		expect(
			await screen.findByText(/Cannot read SSH config/),
		).toBeInTheDocument();
		const input = screen.getByRole("combobox", { name: "SSH alias" });
		fireEvent.change(input, { target: { value: "custom-host" } });
		expect(input).toHaveValue("custom-host");
		fireEvent.blur(input);
		expect(input).toHaveValue("custom-host");
	});
	it("shows loading until the environment list is available", async () => {
		let resolve: (value: unknown) => void = () => {};
		api.list.mockReturnValue(
			new Promise((done) => {
				resolve = done;
			}),
		);
		renderSwitcher(<EnvironmentSwitcher>{null}</EnvironmentSwitcher>);
		expect(screen.getByText("Loading environments…")).toBeInTheDocument();
		expect(
			screen.queryByText("No SSH environments added yet."),
		).not.toBeInTheDocument();
		await act(async () => resolve([]));
		expect(
			await screen.findByText("No SSH environments added yet."),
		).toBeInTheDocument();
	});
	it("keeps another inventory visible when one connection fails", async () => {
		api.list.mockResolvedValue([
			{ id: "a", name: "Alpha", connection: { mode: "alias", alias: "alpha" } },
			{ id: "b", name: "Beta", connection: { mode: "alias", alias: "beta" } },
		]);
		api.inspect.mockImplementation(async (id: string) => {
			if (id === "a") throw new Error("Connection refused");
			return {
				host: "beta",
				user: "user",
				port: 22,
				claude: true,
				codex: false,
			};
		});
		renderSwitcher(<EnvironmentSwitcher>{null}</EnvironmentSwitcher>);
		expect(await screen.findByRole("alert")).toHaveTextContent(
			"Connection refused",
		);
		expect(await screen.findByText("user@beta:22")).toBeInTheDocument();
	});
	it("discards an inventory response after its environment is removed", async () => {
		api.list
			.mockResolvedValueOnce([
				{
					id: "a",
					name: "Alpha",
					connection: { mode: "alias", alias: "alpha" },
				},
			])
			.mockResolvedValue([]);
		api.remove.mockResolvedValue(undefined);
		let resolve: (value: unknown) => void = () => {};
		api.inspect.mockReturnValue(
			new Promise((done) => {
				resolve = done;
			}),
		);
		renderSwitcher(<EnvironmentSwitcher>{null}</EnvironmentSwitcher>);
		fireEvent.click(
			await screen.findByRole("button", { name: "Remove environment" }),
		);
		fireEvent.click(screen.getByRole("button", { name: "Confirm removal" }));
		expect(
			await screen.findByText("No SSH environments added yet."),
		).toBeInTheDocument();
		await act(async () =>
			resolve({
				host: "stale",
				user: "user",
				port: 22,
				claude: true,
				codex: true,
			}),
		);
		expect(screen.queryByText("user@stale:22")).not.toBeInTheDocument();
	});
	it("shows every remote inventory and actions without selecting an environment", async () => {
		api.list.mockResolvedValue([
			{ id: "a", name: "Alpha", connection: { mode: "alias", alias: "alpha" } },
			{ id: "b", name: "Beta", connection: { mode: "alias", alias: "beta" } },
		]);
		api.inspect.mockImplementation(async (id: string) => ({
			host: `${id}.example`,
			user: "user",
			port: 22,
			claude: true,
			codex: false,
		}));
		renderSwitcher(<EnvironmentSwitcher>{null}</EnvironmentSwitcher>);
		expect(await screen.findByText("user@a.example:22")).toBeInTheDocument();
		expect(await screen.findByText("user@b.example:22")).toBeInTheDocument();
		expect(
			screen.queryAllByRole("radio", { name: /open .* configurations/i }),
		).toHaveLength(0);
		expect(screen.queryByText("This computer")).not.toBeInTheDocument();
		expect(
			screen.getAllByRole("button", { name: "Edit environment" }),
		).toHaveLength(2);
	});

	it("opens and dismisses the SSH form as a dialog", async () => {
		api.list.mockResolvedValue([]);
		renderSwitcher(
			<EnvironmentSwitcher>
				<p>Local content</p>
			</EnvironmentSwitcher>,
		);
		const addButton = screen.getByRole("button", {
			name: "Add SSH environment",
		});
		addButton.focus();
		fireEvent.click(addButton);
		expect(
			screen.getByRole("dialog", { name: "Add SSH environment" }),
		).toBeInTheDocument();
		fireEvent.keyDown(document, { key: "Escape" });
		await waitFor(() =>
			expect(
				screen.queryByRole("dialog", { name: "Add SSH environment" }),
			).not.toBeInTheDocument(),
		);
		expect(screen.getByText("Local content")).toBeInTheDocument();
		expect(addButton).toHaveFocus();
	});

	it("rejects option-like aliases before testing a connection", async () => {
		api.list.mockResolvedValue([]);
		renderSwitcher(
			<EnvironmentSwitcher>
				<p>Local content</p>
			</EnvironmentSwitcher>,
		);
		fireEvent.click(
			screen.getByRole("button", { name: "Add SSH environment" }),
		);
		fireEvent.change(screen.getByLabelText("Display name"), {
			target: { value: "Server" },
		});
		fireEvent.change(screen.getByLabelText("SSH alias"), {
			target: { value: "-bad" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Test connection" }));
		expect(screen.getByRole("alert")).toHaveTextContent(/valid alias/i);
		expect(api.test).not.toHaveBeenCalled();
	});
	it("tests alias and manual connections without saving", async () => {
		api.list.mockResolvedValue([]);
		api.test.mockResolvedValue({
			host: "server.example",
			user: "alice",
			port: 2222,
			claude: true,
			codex: false,
		});
		renderSwitcher(
			<EnvironmentSwitcher>
				<p>Local</p>
			</EnvironmentSwitcher>,
		);
		fireEvent.click(
			screen.getByRole("button", { name: "Add SSH environment" }),
		);
		fireEvent.change(screen.getByLabelText("Display name"), {
			target: { value: "Work" },
		});
		fireEvent.change(screen.getByLabelText("SSH alias"), {
			target: { value: "work" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Test connection" }));
		expect(
			await screen.findByText(/alice@server.example:2222/),
		).toBeInTheDocument();
		expect(api.test).toHaveBeenCalledWith({
			name: "Work",
			connection: { mode: "alias", alias: "work" },
		});
		expect(api.save).not.toHaveBeenCalled();
		await selectByLabel("Connection mode", "Host, user and port");
		fireEvent.change(screen.getByLabelText("Host"), {
			target: { value: "server.example" },
		});
		fireEvent.change(screen.getByLabelText("User"), {
			target: { value: "alice" },
		});
		fireEvent.change(screen.getByLabelText("Port"), {
			target: { value: "2222" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Test connection" }));
		expect(
			await screen.findByText(/alice@server.example:2222/),
		).toBeInTheDocument();
		expect(api.test).toHaveBeenLastCalledWith({
			name: "Work",
			connection: {
				mode: "manual",
				host: "server.example",
				user: "alice",
				port: 2222,
			},
		});
		expect(api.save).not.toHaveBeenCalled();
	});

	it("discards stale test results after changing the connection", async () => {
		api.list.mockResolvedValue([]);
		let resolve: (value: unknown) => void = () => {};
		api.test.mockReturnValue(
			new Promise((done) => {
				resolve = done;
			}),
		);
		renderSwitcher(
			<EnvironmentSwitcher>
				<p>Local</p>
			</EnvironmentSwitcher>,
		);
		fireEvent.click(
			screen.getByRole("button", { name: "Add SSH environment" }),
		);
		fireEvent.change(screen.getByLabelText("Display name"), {
			target: { value: "Work" },
		});
		fireEvent.change(screen.getByLabelText("SSH alias"), {
			target: { value: "first" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Test connection" }));
		fireEvent.change(screen.getByLabelText("SSH alias"), {
			target: { value: "second" },
		});
		await act(async () =>
			resolve({
				host: "stale-host",
				user: "a",
				port: 22,
				claude: true,
				codex: true,
			}),
		);
		expect(screen.queryByText(/stale-host/)).not.toBeInTheDocument();
	});
	it("locks the form while saving so a persisted save is never discarded", async () => {
		const record = {
			id: "ssh1",
			name: "Server",
			connection: { mode: "alias", alias: "server" },
		};
		api.list.mockResolvedValueOnce([]).mockResolvedValue([record]);
		let resolveSave: (value: unknown) => void = () => {};
		api.save.mockReturnValue(
			new Promise((done) => {
				resolveSave = done;
			}),
		);
		api.inspect.mockResolvedValue({
			host: "remote",
			user: "bob",
			port: 22,
			claude: true,
			codex: false,
		});
		renderSwitcher(<EnvironmentSwitcher>{null}</EnvironmentSwitcher>);
		fireEvent.click(
			screen.getByRole("button", { name: "Add SSH environment" }),
		);
		fireEvent.change(screen.getByLabelText("Display name"), {
			target: { value: "Server" },
		});
		fireEvent.change(screen.getByLabelText("SSH alias"), {
			target: { value: "server" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Save environment" }));
		await waitFor(() => expect(api.save).toHaveBeenCalledTimes(1));
		// Inputs, mode selector, Cancel and the dialog itself are locked in busy.
		expect(screen.getByLabelText("Display name")).toBeDisabled();
		expect(screen.getByLabelText("SSH alias")).toBeDisabled();
		expect(screen.getByLabelText("Connection mode")).toBeDisabled();
		expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled();
		fireEvent.keyDown(document, { key: "Escape" });
		expect(
			screen.getByRole("dialog", { name: "Add SSH environment" }),
		).toBeInTheDocument();
		await act(async () => resolveSave(record));
		// The completed save is consumed exactly once: no duplicate registration.
		expect(await screen.findByText("bob@remote:22")).toBeInTheDocument();
		expect(api.save).toHaveBeenCalledTimes(1);
	});
	it("rejects an invalid manual port before testing", async () => {
		api.list.mockResolvedValue([]);
		renderSwitcher(
			<EnvironmentSwitcher>
				<p>Local</p>
			</EnvironmentSwitcher>,
		);
		fireEvent.click(
			screen.getByRole("button", { name: "Add SSH environment" }),
		);
		fireEvent.change(screen.getByLabelText("Display name"), {
			target: { value: "Work" },
		});
		await selectByLabel("Connection mode", "Host, user and port");
		fireEvent.change(screen.getByLabelText("Host"), {
			target: { value: "host" },
		});
		fireEvent.change(screen.getByLabelText("User"), {
			target: { value: "alice" },
		});
		fireEvent.change(screen.getByLabelText("Port"), {
			target: { value: "65536" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Test connection" }));
		expect(screen.getByRole("alert")).toHaveTextContent(/port between/);
		expect(api.test).not.toHaveBeenCalled();
	});
	it("saves, selects, and removes an SSH registration without affecting the server", async () => {
		const record = {
			id: "ssh1",
			name: "Server",
			connection: { mode: "alias", alias: "server" },
		};
		api.list
			.mockResolvedValueOnce([])
			.mockResolvedValueOnce([record])
			.mockResolvedValue([]);
		api.save.mockResolvedValue(record);
		api.remove.mockResolvedValue(undefined);
		api.inspect.mockResolvedValue({
			host: "remote",
			user: "bob",
			port: 22,
			claude: true,
			codex: false,
		});
		renderSwitcher(
			<EnvironmentSwitcher>
				<p>Local content</p>
			</EnvironmentSwitcher>,
		);
		fireEvent.click(
			screen.getByRole("button", { name: "Add SSH environment" }),
		);
		fireEvent.change(screen.getByLabelText("Display name"), {
			target: { value: "Server" },
		});
		fireEvent.change(screen.getByLabelText("SSH alias"), {
			target: { value: "server" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Save environment" }));
		expect(await screen.findByText("bob@remote:22")).toBeInTheDocument();
		expect(screen.getByLabelText("Claude Code: Detected")).toBeInTheDocument();
		expect(screen.getByLabelText("Codex: Not detected")).toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Remove environment" }));
		expect(screen.getByText(/server will not be changed/i)).toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Confirm removal" }));
		expect(
			await screen.findByText("No SSH environments added yet."),
		).toBeInTheDocument();
		expect(screen.getByText("Local content")).toBeInTheDocument();
		expect(api.remove).toHaveBeenCalledWith("ssh1");
	});
	it("rolls back optimistic environment removal when remove fails", async () => {
		const alpha = {
			id: "a",
			name: "Alpha",
			connection: { mode: "alias", alias: "alpha" },
		};
		api.list.mockResolvedValue([alpha]);
		api.inspect.mockResolvedValue({
			host: "alpha.example",
			user: "user",
			port: 22,
			claude: true,
			codex: false,
		});
		api.remove.mockRejectedValue(new Error("Permission denied"));
		renderSwitcher(<EnvironmentSwitcher>{null}</EnvironmentSwitcher>);
		expect(await screen.findByText("Alpha")).toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Remove environment" }));
		fireEvent.click(screen.getByRole("button", { name: "Confirm removal" }));
		expect(await screen.findByText(/Permission denied/)).toBeInTheDocument();
		expect(await screen.findByText("Alpha")).toBeInTheDocument();
	});
	it("rolls back optimistic environment edit when save fails", async () => {
		const alpha = {
			id: "a",
			name: "Alpha",
			connection: { mode: "alias", alias: "alpha" },
		};
		api.list.mockResolvedValue([alpha]);
		api.inspect.mockResolvedValue({
			host: "alpha.example",
			user: "user",
			port: 22,
			claude: true,
			codex: false,
		});
		api.save.mockRejectedValue(new Error("Save failed"));
		renderSwitcher(<EnvironmentSwitcher>{null}</EnvironmentSwitcher>);
		expect(await screen.findByText("Alpha")).toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Edit environment" }));
		fireEvent.change(screen.getByLabelText("Display name"), {
			target: { value: "Alpha Renamed" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Save environment" }));
		expect(await screen.findByText(/Save failed/)).toBeInTheDocument();
		expect(screen.getByText("Alpha")).toBeInTheDocument();
		expect(screen.queryByText("Alpha Renamed")).not.toBeInTheDocument();
	});
});
