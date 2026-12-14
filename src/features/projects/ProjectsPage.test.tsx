import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ProjectsPage } from "./ProjectsPage";

const mocks = vi.hoisted(() => ({
	list: vi.fn(),
	register: vi.fn(),
	remove: vi.fn(),
}));

vi.mock("@/lib/ipc/projects", () => ({
	projects: {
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

beforeEach(() => {
	vi.clearAllMocks();
	mocks.list.mockResolvedValue([existing]);
	mocks.register.mockResolvedValue({ ...existing, id: "2", name: "New" });
	mocks.remove.mockResolvedValue(undefined);
});
afterEach(cleanup);

describe("projects", () => {
	it("shows unavailable projects and offers removal", async () => {
		render(<ProjectsPage />);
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
		render(<ProjectsPage />);
		const input = await screen.findByLabelText("Project folder path");
		fireEvent.change(input, { target: { value: "/new" } });
		const submit = screen.getByRole("button", { name: /Add project/ });
		fireEvent.click(submit);
		fireEvent.click(submit);
		expect(mocks.register).toHaveBeenCalledTimes(1);
		expect(submit).toBeDisabled();
		resolveRegister({ ...existing, id: "2", name: "New" });
		await waitFor(() => expect(submit).not.toBeDisabled());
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
		render(<ProjectsPage />);
		const input = await screen.findByLabelText("Project folder path");
		fireEvent.change(input, { target: { value: "/missing" } });
		fireEvent.click(screen.getByRole("button", { name: /Add project/ }));
		const row = await screen.findByText("Missing");
		await waitFor(() =>
			expect(row.closest("li")?.dataset.highlighted).toBe("true"),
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
		render(<ProjectsPage />);
		const input = await screen.findByLabelText("Project folder path");
		fireEvent.change(input, { target: { value: "/missing" } });
		fireEvent.click(screen.getByRole("button", { name: /Add project/ }));
		const row = await screen.findByText("Other");
		await waitFor(() =>
			expect(row.closest("li")?.dataset.highlighted).toBe("true"),
		);
		const missingRow = screen.getByText("Missing");
		expect(missingRow.closest("li")?.dataset.highlighted).toBeUndefined();
	});

	it("treats NotFound on remove as idempotent success", async () => {
		mocks.remove.mockRejectedValue(
			Object.assign(new Error("Not found: 1"), { code: "NotFound" }),
		);
		render(<ProjectsPage />);
		fireEvent.click(
			await screen.findByRole("button", { name: /Remove from list/ }),
		);
		await waitFor(() => expect(screen.queryByText("Missing")).toBeNull());
		expect(
			screen.queryByText("Could not complete project operation"),
		).toBeNull();
	});
});
