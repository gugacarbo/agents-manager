import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LibrarySourceDialog } from "./LibrarySourceDialog";

const { setSourceMock } = vi.hoisted(() => ({
	setSourceMock: vi.fn(),
}));

vi.mock("@/lib/ipc/library", () => ({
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

		render(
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

		render(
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
});
