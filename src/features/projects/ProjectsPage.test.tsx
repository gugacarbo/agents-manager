import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
	within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ProjectsPage } from "./ProjectsPage";

const mocks = vi.hoisted(() => ({
	list: vi.fn(),
	register: vi.fn(),
	remove: vi.fn(),
	listForScope: vi.fn(),
	pickFolder: vi.fn(),
}));

vi.mock("@tanstack/react-router", async () => {
	const { createElement } = await import("react");
	return {
		Link: ({
			children,
			"aria-label": label,
			"aria-describedby": describedBy,
		}: {
			children: React.ReactNode;
			"aria-label"?: string;
			"aria-describedby"?: string;
		}) =>
			createElement(
				"a",
				{ href: "#", "aria-label": label, "aria-describedby": describedBy },
				children,
			),
	};
});

vi.mock("@/lib/ipc/configs", () => ({
	configsScopeQueryKey: (id: string, kind: string) => ["configs", id, kind],
	configs: {
		listForScope: (id: string, kind: string) => mocks.listForScope(id, kind),
	},
}));

vi.mock("@/lib/ipc/projects", () => ({
	projectsQueryKey: ["projects"] as const,
	projects: {
		pickFolder: () => mocks.pickFolder(),
		list: () => mocks.list(),
		register: (path: string) => mocks.register(path),
		remove: (id: string) => mocks.remove(id),
		message: (err: unknown) => (err instanceof Error ? err.message : "Error"),
	},
}));

const existing = {
	id: "1",
	name: "Missing",
	rootPath: "/missing",
	addedAt: "today",
	available: false,
};

function renderPage() {
	const client = new QueryClient({
		defaultOptions: {
			queries: { retry: false },
		},
	});
	return render(
		<QueryClientProvider client={client}>
			<ProjectsPage />
		</QueryClientProvider>,
	);
}

beforeEach(() => {
	vi.clearAllMocks();
	mocks.list.mockResolvedValue([existing]);
	mocks.register.mockResolvedValue({ ...existing, id: "2", name: "New" });
	mocks.remove.mockResolvedValue(undefined);
	mocks.listForScope.mockResolvedValue([]);
	mocks.pickFolder.mockResolvedValue("/picked/project");
});
afterEach(cleanup);

describe("projects", () => {
	it("fills the project path from the folder picker", async () => {
		renderPage();
		fireEvent.click(screen.getByRole("button", { name: /Add project/ }));
		fireEvent.click(
			within(screen.getByRole("dialog")).getByRole("button", {
				name: "Browse",
			}),
		);
		await waitFor(() =>
			expect(screen.getByLabelText("Project folder path")).toHaveValue(
				"/picked/project",
			),
		);
	});
	it("summarizes existing configuration files for the selected project", async () => {
		mocks.list.mockResolvedValue([{ ...existing, available: true }]);
		mocks.listForScope.mockResolvedValue([{ exists: true }, { exists: false }]);
		renderPage();
		await waitFor(() =>
			expect(screen.getAllByText("1 configuration file found")).toHaveLength(3),
		);
		expect(mocks.listForScope).toHaveBeenCalledWith("1", "codex");
	});

	it("shows unavailable projects and offers removal", async () => {
		renderPage();
		expect(await screen.findByText("Unavailable")).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: /Remove from list/ }),
		).toBeInTheDocument();
	});

	it("disables submit while pending so a double submit registers once", async () => {
		let resolveRegister!: (value: typeof existing) => void;
		mocks.register.mockReturnValue(
			new Promise((resolve) => {
				resolveRegister = resolve;
			}),
		);
		renderPage();
		fireEvent.click(screen.getByRole("button", { name: /Add project/ }));
		const input = await screen.findByLabelText("Project folder path");
		fireEvent.change(input, { target: { value: "/new" } });
		const submit = screen
			.getByRole("dialog")
			.querySelector("button[type=submit]");
		if (!submit) throw new Error("Missing submit");
		fireEvent.click(submit);
		fireEvent.click(submit);
		await waitFor(() => expect(mocks.register).toHaveBeenCalledTimes(1));
		expect(submit).toBeDisabled();
		mocks.list.mockResolvedValue([
			existing,
			{ ...existing, id: "2", name: "New" },
		]);
		resolveRegister({ ...existing, id: "2", name: "New" });
		await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
		expect(
			screen.queryByText("Could not complete project operation"),
		).toBeNull();
	});

	it("treats DuplicateProject as success pointing at the existing row", async () => {
		mocks.register.mockRejectedValue(
			Object.assign(new Error("Project already registered: /missing"), {
				code: "DuplicateProject",
				duplicateId: "1",
			}),
		);
		renderPage();
		fireEvent.click(screen.getByRole("button", { name: /Add project/ }));
		const input = await screen.findByLabelText("Project folder path");
		fireEvent.change(input, { target: { value: "/missing" } });
		fireEvent.click(
			within(screen.getByRole("dialog")).getByRole("button", {
				name: "Add project",
			}),
		);
		await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
		expect(screen.getByRole("button", { name: /Missing/ })).toHaveAttribute(
			"aria-current",
			"true",
		);
		expect(
			screen.queryByText("Could not complete project operation"),
		).toBeNull();
	});

	it("prioritizes duplicateRootPath over duplicate id and the typed path", async () => {
		const other = { ...existing, id: "2", name: "Other", rootPath: "/other" };
		mocks.list.mockResolvedValue([existing, other]);
		// duplicateId points at "1" (/missing, also the typed path), but
		// duplicateRootPath — the authoritative root from the backend —
		// points at "2" (/other) and must win.
		mocks.register.mockRejectedValue(
			Object.assign(new Error("Project already registered: /other"), {
				code: "DuplicateProject",
				duplicateId: "1",
				duplicateRootPath: "/other",
			}),
		);
		renderPage();
		fireEvent.click(screen.getByRole("button", { name: /Add project/ }));
		const input = await screen.findByLabelText("Project folder path");
		fireEvent.change(input, { target: { value: "/missing" } });
		fireEvent.click(
			within(screen.getByRole("dialog")).getByRole("button", {
				name: "Add project",
			}),
		);
		await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
		expect(screen.getByRole("button", { name: /Other/ })).toHaveAttribute(
			"aria-current",
			"true",
		);
		expect(screen.getByRole("button", { name: /Missing/ })).not.toHaveAttribute(
			"aria-current",
		);
	});

	it("clears search when a duplicate project is selected", async () => {
		const other = { ...existing, id: "2", name: "Other", rootPath: "/other" };
		mocks.list.mockResolvedValue([existing, other]);
		mocks.register.mockRejectedValue(
			Object.assign(new Error("Duplicate"), {
				code: "DuplicateProject",
				duplicateId: "2",
			}),
		);
		renderPage();
		fireEvent.click(
			await screen.findByRole("button", { name: "Search projects" }),
		);
		fireEvent.change(screen.getByRole("textbox", { name: "Search projects" }), {
			target: { value: "nothing" },
		});
		expect(screen.getByText("No matching projects.")).toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: "Clear search" }));
		expect(screen.getByRole("button", { name: /Other/ })).toBeInTheDocument();
		fireEvent.change(screen.getByRole("textbox", { name: "Search projects" }), {
			target: { value: "Missing" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Add project" }));
		fireEvent.change(await screen.findByLabelText("Project folder path"), {
			target: { value: "/other" },
		});
		fireEvent.click(
			within(screen.getByRole("dialog")).getByRole("button", {
				name: "Add project",
			}),
		);
		await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
		expect(screen.getByRole("button", { name: /Other/ })).toHaveAttribute(
			"aria-current",
			"true",
		);
		expect(
			screen.getByRole("textbox", { name: "Search projects" }),
		).toHaveValue("");
	});

	it("treats NotFound on remove as idempotent success", async () => {
		mocks.list.mockResolvedValueOnce([existing]).mockResolvedValue([]);
		mocks.remove.mockRejectedValue(
			Object.assign(new Error("Not found: 1"), { code: "NotFound" }),
		);
		renderPage();
		fireEvent.click(
			await screen.findByRole("button", { name: /Remove from list/ }),
		);
		fireEvent.click(screen.getByRole("button", { name: "Remove from list" }));
		await waitFor(() => expect(screen.queryByText("Missing")).toBeNull());
		expect(
			screen.queryByText("Could not complete project operation"),
		).toBeNull();
	});

	it("rolls back optimistic removal and displays error when remove fails", async () => {
		mocks.remove.mockRejectedValue(new Error("Disk busy"));
		renderPage();
		fireEvent.click(
			await screen.findByRole("button", { name: /Remove from list/ }),
		);
		fireEvent.click(screen.getByRole("button", { name: "Remove from list" }));
		expect(await screen.findByRole("alert")).toHaveTextContent("Disk busy");
		expect(screen.getByRole("alertdialog")).toBeInTheDocument();
		expect(
			within(screen.getByRole("alertdialog")).getByRole("button", {
				name: "Remove from list",
			}),
		).toBeEnabled();
		fireEvent.click(
			within(screen.getByRole("alertdialog")).getByRole("button", {
				name: "Cancel",
			}),
		);
		expect(screen.getByRole("button", { name: /Missing/ })).toBeInTheDocument();
	});
});
