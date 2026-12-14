import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { toast } from "sonner";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppUpdateBanner } from "@/components/shell/AppUpdateBanner";
import { checkForAppUpdate, getAppVersion } from "@/lib/ipc/updater";
import { UpdatesSetting } from "./UpdatesSetting";

const desktop = vi.hoisted(() => ({ value: true }));
vi.mock("@/lib/ipc/agents", () => ({
	isTauriRuntime: () => desktop.value,
}));
vi.mock("@/lib/ipc/updater", async (original) => ({
	...(await original<typeof import("@/lib/ipc/updater")>()),
	checkForAppUpdate: vi.fn(),
	getAppVersion: vi.fn(),
}));

afterEach(() => {
	cleanup();
	vi.resetAllMocks();
	desktop.value = true;
});

function renderUpdates() {
	const client = new QueryClient({
		defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
	});
	return render(
		<QueryClientProvider client={client}>
			<UpdatesSetting />
		</QueryClientProvider>,
	);
}

describe("UpdatesSetting", () => {
	it("shows the current version and confirms when up to date", async () => {
		vi.mocked(getAppVersion).mockResolvedValue("0.1.0");
		vi.mocked(checkForAppUpdate).mockResolvedValue(null);
		const success = vi.spyOn(toast, "success").mockImplementation(() => "ok");

		renderUpdates();
		expect(await screen.findByText(/Current version: v0\.1\.0/)).toBeVisible();

		fireEvent.click(screen.getByRole("button", { name: "Check for updates" }));
		await waitFor(() =>
			expect(success).toHaveBeenCalledWith("You are on the latest version."),
		);
		success.mockRestore();
	});

	it("renders available update notes and installs on confirmation", async () => {
		const installAndRelaunch = vi.fn().mockResolvedValue(undefined);
		vi.mocked(getAppVersion).mockResolvedValue("0.1.0");
		vi.mocked(checkForAppUpdate).mockResolvedValue({
			version: "0.2.0",
			currentVersion: "0.1.0",
			date: "2026-12-09T00:00:00Z",
			body: "Added automated releases.",
			installAndRelaunch,
			close: vi.fn().mockResolvedValue(undefined),
		});

		renderUpdates();
		expect(
			await screen.findByText("Version v0.2.0 available"),
		).toBeInTheDocument();
		expect(screen.getByText("Added automated releases.")).toBeInTheDocument();

		fireEvent.click(screen.getByRole("button", { name: "Update & restart" }));
		await waitFor(() => expect(installAndRelaunch).toHaveBeenCalledTimes(1));
	});

	it("on the web, does not claim to be on the latest version", async () => {
		desktop.value = false;
		vi.mocked(getAppVersion).mockResolvedValue("0.1.0");
		vi.mocked(checkForAppUpdate).mockResolvedValue(null);

		renderUpdates();
		expect(
			await screen.findByText(/available only in the desktop app/),
		).toBeInTheDocument();
		expect(
			screen.queryByRole("button", { name: "Check for updates" }),
		).not.toBeInTheDocument();
		expect(screen.queryByText(/latest version/i)).not.toBeInTheDocument();
		expect(checkForAppUpdate).not.toHaveBeenCalled();
	});

	it("warns about the elevation prompt for deb/rpm bundles before installing", async () => {
		vi.mocked(getAppVersion).mockResolvedValue("0.1.0");
		vi.mocked(checkForAppUpdate).mockResolvedValue({
			version: "0.2.0",
			currentVersion: "0.1.0",
			date: null,
			body: null,
			bundleFormat: "deb",
			installAndRelaunch: vi.fn().mockResolvedValue(undefined),
			close: vi.fn().mockResolvedValue(undefined),
		});

		renderUpdates();
		expect(
			await screen.findByText(/administrator privileges \(pkexec\)/),
		).toBeInTheDocument();
	});

	it("fails safe with the elevation warning for unknown bundle formats", async () => {
		vi.mocked(getAppVersion).mockResolvedValue("0.1.0");
		vi.mocked(checkForAppUpdate).mockResolvedValue({
			version: "0.2.0",
			currentVersion: "0.1.0",
			date: null,
			body: null,
			bundleFormat: "unknown",
			installAndRelaunch: vi.fn().mockResolvedValue(undefined),
			close: vi.fn().mockResolvedValue(undefined),
		});

		renderUpdates();
		expect(
			await screen.findByText(/administrator privileges \(pkexec\)/),
		).toBeInTheDocument();
	});

	it("titles install failures as install failures, not check failures", async () => {
		vi.mocked(getAppVersion).mockResolvedValue("0.1.0");
		vi.mocked(checkForAppUpdate).mockResolvedValue({
			version: "0.2.0",
			currentVersion: "0.1.0",
			date: null,
			body: null,
			installAndRelaunch: vi.fn().mockRejectedValue(new Error("install boom")),
			close: vi.fn().mockResolvedValue(undefined),
		});

		renderUpdates();
		fireEvent.click(
			await screen.findByRole("button", { name: "Update & restart" }),
		);
		expect(
			await screen.findByText("Update install failed"),
		).toBeInTheDocument();
		expect(screen.getByText("install boom")).toBeInTheDocument();
		expect(screen.queryByText("Update check failed")).not.toBeInTheDocument();
	});

	it("shows an error alert when checking for updates fails", async () => {
		vi.mocked(getAppVersion).mockResolvedValue("0.1.0");
		vi.mocked(checkForAppUpdate).mockRejectedValue(new Error("Network error"));

		renderUpdates();
		expect(await screen.findByText("Update check failed")).toBeInTheDocument();
		expect(screen.getByText("Network error")).toBeInTheDocument();
	});
});

describe("AppUpdateBanner", () => {
	it("renders version info and invokes install and dismiss handlers", () => {
		const onInstall = vi.fn();
		const onDismiss = vi.fn();
		render(
			<AppUpdateBanner
				version="0.3.0"
				isInstalling={false}
				downloadProgress={null}
				onInstall={onInstall}
				onDismiss={onDismiss}
			/>,
		);
		expect(screen.getByText("Update available")).toBeInTheDocument();
		expect(screen.getByText(/v0\.3\.0/)).toBeInTheDocument();

		fireEvent.click(screen.getByRole("button", { name: "Update & restart" }));
		expect(onInstall).toHaveBeenCalledTimes(1);

		fireEvent.click(
			screen.getByRole("button", { name: "Dismiss update notification" }),
		);
		expect(onDismiss).toHaveBeenCalledTimes(1);
	});

	it("warns about elevation before installing deb/rpm bundles", () => {
		render(
			<AppUpdateBanner
				version="0.3.0"
				bundleFormat="deb"
				isInstalling={false}
				downloadProgress={null}
				onInstall={vi.fn()}
				onDismiss={vi.fn()}
			/>,
		);
		expect(
			screen.getByText(/administrator privileges \(pkexec\)/),
		).toBeVisible();
	});

	it("fails safe with the elevation warning for unknown bundle formats", () => {
		render(
			<AppUpdateBanner
				version="0.3.0"
				bundleFormat="unknown"
				isInstalling={false}
				downloadProgress={null}
				onInstall={vi.fn()}
				onDismiss={vi.fn()}
			/>,
		);
		expect(
			screen.getByText(/administrator privileges \(pkexec\)/),
		).toBeVisible();
	});

	it("does not warn about elevation for appimage bundles", () => {
		render(
			<AppUpdateBanner
				version="0.3.0"
				bundleFormat="appimage"
				isInstalling={false}
				downloadProgress={null}
				onInstall={vi.fn()}
				onDismiss={vi.fn()}
			/>,
		);
		expect(screen.queryByText(/pkexec/)).not.toBeInTheDocument();
	});
});
