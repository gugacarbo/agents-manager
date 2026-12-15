import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LibrarySourceDialog } from "./LibrarySourceDialog";

function createTestQueryClient() {
	return new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
}

function renderWithQuery(ui: ReactNode, queryClient = createTestQueryClient()) {
	return render(
		<QueryClientProvider client={queryClient}>{ui}</QueryClientProvider>,
	);
}

const { setSourceMock } = vi.hoisted(() => ({
	setSourceMock: vi.fn(),
}));

vi.mock("@/lib/ipc/library", () => ({
	libraryItemsQueryKey: ["library-items"] as const,
	librarySourceQueryKey: ["library-source"] as const,
	libraryImportCandidatesQueryKey: ["library-import-candidates"] as const,
	library: {
		setSource: setSourceMock,
		message: (err: unknown) =>
			err instanceof Error ? err.message : String(err),
	},
}));

afterEach(cleanup);

beforeEach(() => {
	setSourceMock.mockReset().mockResolvedValue({
		kind: "local",
		localPath: "/tmp/lib",
	});
});

describe("LibrarySourceDialog", () => {
	it("saves a local directory source", async () => {
		const onSaved = vi.fn().mockResolvedValue(undefined);
		const onOpenChange = vi.fn();

		renderWithQuery(
			<LibrarySourceDialog
				open
				onOpenChange={onOpenChange}
				source={{
					kind: "local",
					localPath: "/home/user/old-lib",
					sshEnvId: null,
					remotePath: null,
				}}
				sshEnvs={[]}
				onSaved={onSaved}
			/>,
		);

		const input = screen.getByLabelText("Local directory path");
		fireEvent.change(input, { target: { value: "/home/user/new-lib" } });
		fireEvent.click(screen.getByRole("button", { name: "Save source" }));

		await waitFor(() =>
			expect(setSourceMock).toHaveBeenCalledWith({
				kind: "local",
				localPath: "/home/user/new-lib",
			}),
		);
		expect(onSaved).toHaveBeenCalledTimes(1);
		expect(onOpenChange).toHaveBeenCalledWith(false);
	});

	it("switches to SSH directory mode and saves an SSH source", async () => {
		const onSaved = vi.fn().mockResolvedValue(undefined);
		const onOpenChange = vi.fn();

		renderWithQuery(
			<LibrarySourceDialog
				open
				onOpenChange={onOpenChange}
				source={{
					kind: "local",
					localPath: "/home/user/old-lib",
					sshEnvId: null,
					remotePath: null,
				}}
				sshEnvs={[
					{
						id: "env-1",
						name: "prod-box",
						connection: { mode: "alias", alias: "prod" },
					},
				]}
				onSaved={onSaved}
			/>,
		);

		const sshTab = screen.getByRole("tab", { name: "SSH directory" });
		fireEvent.mouseDown(sshTab, { button: 0, ctrlKey: false });
		fireEvent.click(sshTab);

		const remoteInput = await screen.findByLabelText("Remote directory path");
		fireEvent.change(remoteInput, { target: { value: "~/shared-library" } });
		fireEvent.click(screen.getByRole("button", { name: "Save source" }));

		await waitFor(() =>
			expect(setSourceMock).toHaveBeenCalledWith({
				kind: "ssh",
				sshEnvId: "env-1",
				remotePath: "~/shared-library",
			}),
		);
		expect(onSaved).toHaveBeenCalledTimes(1);
		expect(onOpenChange).toHaveBeenCalledWith(false);
	});

	it("optimistically updates cached source and rolls back on error", async () => {
		const queryClient = createTestQueryClient();
		const initialSource = {
			kind: "local" as const,
			localPath: "/home/user/old-lib",
			sshEnvId: null,
			remotePath: null,
		};
		queryClient.setQueryData(["library-source"], initialSource);

		let rejectSave: (err: Error) => void = () => {};
		setSourceMock.mockImplementationOnce(
			() =>
				new Promise((_resolve, reject) => {
					rejectSave = reject;
				}),
		);

		renderWithQuery(
			<LibrarySourceDialog
				open
				onOpenChange={vi.fn()}
				source={initialSource}
				sshEnvs={[]}
				onSaved={vi.fn().mockResolvedValue(undefined)}
			/>,
			queryClient,
		);

		fireEvent.change(screen.getByLabelText("Local directory path"), {
			target: { value: "/home/user/new-lib" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Save source" }));

		await waitFor(() =>
			expect(queryClient.getQueryData(["library-source"])).toEqual({
				kind: "local",
				localPath: "/home/user/new-lib",
			}),
		);

		rejectSave(new Error("permission denied"));

		expect(await screen.findByText("permission denied")).toBeInTheDocument();
		expect(queryClient.getQueryData(["library-source"])).toEqual(initialSource);
	});
});
