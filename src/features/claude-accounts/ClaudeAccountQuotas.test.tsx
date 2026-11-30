import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	act,
	cleanup,
	fireEvent,
	render,
	renderHook,
	screen,
	waitFor,
	within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
	DesktopPreferenceApply,
	DesktopPreferencePreview,
	DesktopQuotaProfile_Serialize,
	DesktopQuotaRefresh_Serialize,
	DesktopQuotaState_Serialize,
} from "@/lib/claude-accounts";
import { ClaudeAccountQuotas } from "./ClaudeAccountQuotas";
import { useDesktopPreferences } from "./useDesktopPreferences";

const api = vi.hoisted(() => ({
	list: vi.fn(),
	create: vi.fn(),
	open: vi.fn(),
	openProfile: vi.fn(),
	link: vi.fn(),
	refresh: vi.fn(),
	listConversations: vi.fn(),
	importConversations: vi.fn(),
	previewPreferences: vi.fn(),
	setPreferenceException: vi.fn(),
	applyPreferences: vi.fn(),
	undoPreferences: vi.fn(),
}));
vi.mock("@/lib/claude-accounts", () => ({
	listClaudeDesktopQuotaProfiles: api.list,
	createClaudeDesktopQuotaProfile: api.create,
	openClaudeDesktopQuotaLogin: api.open,
	openClaudeDesktopQuotaProfile: api.openProfile,
	linkClaudeDesktopQuotaAccount: api.link,
	refreshClaudeDesktopQuota: api.refresh,
	listClaudeDesktopConversations: api.listConversations,
	importClaudeDesktopConversations: api.importConversations,
	previewClaudeDesktopPreferences: api.previewPreferences,
	setClaudeDesktopPreferenceException: api.setPreferenceException,
	applyClaudeDesktopPreferences: api.applyPreferences,
	undoClaudeDesktopPreferences: api.undoPreferences,
}));

function renderQuotas() {
	const client = new QueryClient({
		defaultOptions: {
			queries: {
				retry: false,
			},
		},
	});
	return render(
		<QueryClientProvider client={client}>
			<ClaudeAccountQuotas />
		</QueryClientProvider>,
	);
}

const empty: DesktopQuotaState_Serialize = {
	account: null,
	last_attempt_at: null,
	last_success: null,
	error: null,
};
const historical: DesktopQuotaState_Serialize = {
	account: { display_name: "Personal", email: null },
	last_attempt_at: "2026-11-27T10:00:00Z",
	last_success: {
		collected_at: "2026-11-27T09:00:00Z",
		five_hour: { utilization: 0, resets_at: null },
		seven_day: { utilization: null, resets_at: "2026-11-30T19:00:00Z" },
	},
	error: null,
};
const profile = (
	id: string,
	state = empty,
	is_default = false,
	shares_default_quota = false,
): DesktopQuotaProfile_Serialize => ({
	id,
	state,
	is_default,
	shares_default_quota,
});
const result = (
	status: DesktopQuotaRefresh_Serialize["status"],
	state = historical,
	retry_after_seconds: number | null = null,
): DesktopQuotaRefresh_Serialize => ({ status, state, retry_after_seconds });
beforeEach(() => {
	vi.clearAllMocks();
	api.list.mockResolvedValue([profile("default", empty, true)]);
	api.create.mockResolvedValue(profile("new"));
	api.open.mockResolvedValue(undefined);
	api.openProfile.mockResolvedValue(undefined);
	api.link.mockResolvedValue(profile("default", historical, true));
	api.refresh.mockResolvedValue(result("updated"));
	api.listConversations.mockResolvedValue({
		sessions: [],
		unavailableOrigins: [],
	});
	api.importConversations.mockResolvedValue([]);
});
afterEach(cleanup);

describe("Claude Desktop quota", () => {
	const work = {
		...historical,
		account: { display_name: "Work", email: null },
	};
	const twoAccounts = () => {
		api.list.mockResolvedValue([
			profile("default", historical, true),
			profile("work", work),
		]);
		api.refresh.mockImplementation(async (id: string) =>
			result("updated", id === "work" ? work : historical),
		);
	};
	const enableImport = async () => {
		fireEvent.click(
			await screen.findByRole("checkbox", {
				name: "Import conversations when switching",
			}),
		);
	};

	it("labels Desktop accounts consistently across quotas, preferences, and conversation import", async () => {
		const personal = {
			...historical,
			account: { display_name: "Personal", email: "personal@example.test" },
		};
		const office = {
			...historical,
			account: { display_name: "Work", email: "work@example.test" },
		};
		const legacy = {
			...historical,
			account: { display_name: "Legacy", email: null },
		};
		api.list.mockResolvedValue([
			profile("default", personal, true),
			profile("work", office),
			profile("legacy", legacy),
		]);
		api.refresh.mockImplementation(async (id: string) =>
			result(
				"wait",
				id === "default" ? personal : id === "work" ? office : legacy,
			),
		);
		renderQuotas();
		expect(
			await screen.findByRole("region", {
				name: "personal@example.test (default)",
			}),
		).toBeVisible();
		expect(
			screen.getByRole("region", { name: "work@example.test (work)" }),
		).toBeVisible();
		expect(
			screen.getByRole("region", { name: "Legacy (legacy)" }),
		).toBeVisible();
		const reference = screen.getByRole("combobox", {
			name: "Reference profile",
		});
		expect(
			within(reference).getByRole("option", {
				name: "personal@example.test (default)",
			}),
		).toBeInTheDocument();
		expect(
			screen.getByRole("checkbox", { name: "work@example.test (work)" }),
		).toBeInTheDocument();
		await enableImport();
		const source = screen.getByRole("combobox", { name: "Source account" });
		const destination = screen.getByRole("combobox", {
			name: "Destination account",
		});
		expect(
			within(source).getByRole("option", {
				name: "personal@example.test (default)",
			}),
		).toBeInTheDocument();
		expect(
			within(destination).getByRole("option", {
				name: "work@example.test (work)",
			}),
		).toBeInTheDocument();
		expect(
			within(destination).getByRole("option", { name: "Legacy (legacy)" }),
		).toBeInTheDocument();
	});

	it("lists nothing until the import opt-in is enabled, and cancelling never lists or imports", async () => {
		twoAccounts();
		renderQuotas();
		await screen.findAllByText(/latest collection/i);
		expect(api.listConversations).not.toHaveBeenCalled();
		expect(
			screen.queryByRole("combobox", { name: "Source account" }),
		).toBeNull();
		fireEvent.click(
			screen.getByRole("checkbox", {
				name: "Import conversations when switching",
			}),
		);
		fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
		expect(api.listConversations).not.toHaveBeenCalled();
		expect(api.importConversations).not.toHaveBeenCalled();
		expect(
			screen.queryByRole("combobox", { name: "Source account" }),
		).toBeNull();
		// The simple switch stays available.
		const openWork = await screen.findByRole("button", {
			name: "Open Work (work)",
		});
		expect(openWork).toBeVisible();
		fireEvent.click(openWork);
		await waitFor(() => expect(api.openProfile).toHaveBeenCalledWith("work"));
	});

	it("selects and confirms conversation imports before switching, then shows per-session results", async () => {
		twoAccounts();
		api.listConversations.mockResolvedValue({
			sessions: [
				{
					id: "session-a",
					title: "Design review",
					origin: "SSH: build host",
					available: true,
					reason: null,
				},
				{
					id: "session-b",
					title: "Active session",
					origin: "Local",
					available: false,
					reason: "Session is active",
				},
			],
			unavailableOrigins: [],
		});
		api.importConversations.mockResolvedValue([
			{ id: "session-a", status: "imported", reason: null },
		]);
		renderQuotas();
		await screen.findAllByText(/latest collection/i);
		await enableImport();
		fireEvent.change(screen.getByRole("combobox", { name: "Source account" }), {
			target: { value: "default" },
		});
		fireEvent.change(
			screen.getByRole("combobox", { name: "Destination account" }),
			{
				target: { value: "work" },
			},
		);
		fireEvent.click(screen.getByRole("button", { name: "Find conversations" }));
		expect(await screen.findByText("Design review")).toBeVisible();
		expect(screen.getByText("SSH: build host")).toBeVisible();
		expect(screen.getByText(/Session is active/)).toBeVisible();
		const checkbox = screen.getByRole("checkbox", { name: /Design review/ });
		fireEvent.click(checkbox);
		fireEvent.click(
			screen.getByRole("button", { name: "Import selected conversations" }),
		);
		expect(
			await screen.findByRole("dialog", {
				name: "Confirm conversation import",
			}),
		).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: "Confirm import" }));
		expect(await screen.findByText(/Imported: Design review/)).toBeVisible();
		expect(api.importConversations).toHaveBeenCalledWith("default", "work", [
			"session-a",
		]);
		expect(
			within(
				screen.getByRole("region", { name: "Conversation import" }),
			).getByRole("button", { name: "Open destination account" }),
		).toBeVisible();
	});

	it("retries only unavailable conversations after a partial import", async () => {
		twoAccounts();
		api.listConversations.mockResolvedValue({
			sessions: [
				{
					id: "ready",
					title: "Ready session",
					origin: "Local",
					available: true,
					reason: null,
				},
				{
					id: "remote",
					title: "Remote session",
					origin: "SSH: builder",
					available: true,
					reason: null,
				},
			],
			unavailableOrigins: [],
		});
		api.importConversations
			.mockResolvedValueOnce([
				{ id: "ready", status: "imported", reason: null },
				{ id: "remote", status: "unavailable", reason: "Host is offline" },
			])
			.mockResolvedValueOnce([
				{ id: "remote", status: "imported", reason: null },
			]);
		renderQuotas();
		await screen.findAllByText(/latest collection/i);
		await enableImport();
		fireEvent.click(screen.getByRole("button", { name: "Find conversations" }));
		fireEvent.click(
			await screen.findByRole("checkbox", { name: /Ready session/ }),
		);
		fireEvent.click(screen.getByRole("checkbox", { name: /Remote session/ }));
		fireEvent.click(
			screen.getByRole("button", { name: "Import selected conversations" }),
		);
		fireEvent.click(screen.getByRole("button", { name: "Confirm import" }));
		fireEvent.click(
			await screen.findByRole("button", {
				name: "Retry unavailable conversations",
			}),
		);
		await waitFor(() =>
			expect(api.importConversations).toHaveBeenCalledTimes(2),
		);
		expect(api.importConversations).toHaveBeenNthCalledWith(
			2,
			"default",
			"work",
			["remote"],
		);
		expect(await screen.findByText("Imported: Remote session")).toBeVisible();
	});

	// --- Edge case 3: unavailable origin/session --------------------------------------------------------

	it("EC3 shows unavailable sessions and origins with a reason, never imports them, and keeps the switch available", async () => {
		twoAccounts();
		api.listConversations.mockResolvedValue({
			sessions: [
				{
					id: "local-ok",
					title: "Local session",
					origin: "Local",
					available: true,
					reason: null,
				},
				{
					id: "remote-down",
					title: "Remote session",
					origin: "SSH: builder",
					available: false,
					reason: "Host did not answer",
				},
			],
			unavailableOrigins: ["builder"],
		});
		renderQuotas();
		await screen.findAllByText(/latest collection/i);
		await enableImport();
		fireEvent.click(screen.getByRole("button", { name: "Find conversations" }));
		expect(
			await screen.findByText(/Unavailable: Host did not answer/),
		).toBeVisible();
		expect(screen.getByText("builder")).toBeVisible();
		const remote = screen.getByRole("checkbox", { name: /Remote session/ });
		expect(remote).toBeDisabled();
		fireEvent.click(screen.getByRole("checkbox", { name: /Local session/ }));
		fireEvent.click(
			screen.getByRole("button", { name: "Import selected conversations" }),
		);
		fireEvent.click(screen.getByRole("button", { name: "Confirm import" }));
		await waitFor(() =>
			expect(api.importConversations).toHaveBeenCalledTimes(1),
		);
		expect(api.importConversations).toHaveBeenCalledWith("default", "work", [
			"local-ok",
		]);
		expect(
			screen.getByRole("button", { name: "Open destination account" }),
		).toBeVisible();
	});

	it("EC3 keeps the switch available when listing fails and offers to retry", async () => {
		twoAccounts();
		api.listConversations.mockRejectedValue("desktop_running");
		renderQuotas();
		await screen.findAllByText(/latest collection/i);
		await enableImport();
		fireEvent.click(screen.getByRole("button", { name: "Find conversations" }));
		expect(await screen.findByRole("alert")).toHaveTextContent(
			/could not list/i,
		);
		const open = screen.getByRole("button", {
			name: "Open destination account",
		});
		expect(open).toBeVisible();
		expect(api.importConversations).not.toHaveBeenCalled();
		fireEvent.click(open);
		await waitFor(() => expect(api.openProfile).toHaveBeenCalledWith("work"));
	});

	// --- Edge case 4: already existing / deleted / newer in the destination -------------------------------

	it("EC4 shows skipped sessions with their reason and does not import them again", async () => {
		twoAccounts();
		api.listConversations.mockResolvedValue({
			sessions: [
				{
					id: "existing",
					title: "Existing session",
					origin: "Local",
					available: true,
					reason: null,
				},
			],
			unavailableOrigins: [],
		});
		api.importConversations.mockResolvedValue([
			{
				id: "existing",
				status: "skipped",
				reason: "The destination already has this conversation.",
			},
		]);
		renderQuotas();
		await screen.findAllByText(/latest collection/i);
		await enableImport();
		fireEvent.click(screen.getByRole("button", { name: "Find conversations" }));
		fireEvent.click(
			await screen.findByRole("checkbox", { name: /Existing session/ }),
		);
		fireEvent.click(
			screen.getByRole("button", { name: "Import selected conversations" }),
		);
		fireEvent.click(screen.getByRole("button", { name: "Confirm import" }));
		expect(
			await screen.findByText(
				/Skipped: Existing session — The destination already has this conversation/,
			),
		).toBeVisible();
		expect(
			screen.queryByRole("button", {
				name: "Retry unavailable conversations",
			}),
		).toBeNull();
	});

	// --- Edge case 5: individual failure --------------------------------------------------------------------

	it("EC5 shows an individual failure and retries only that session", async () => {
		twoAccounts();
		api.listConversations.mockResolvedValue({
			sessions: [
				{
					id: "ok",
					title: "Good session",
					origin: "Local",
					available: true,
					reason: null,
				},
				{
					id: "broken",
					title: "Broken session",
					origin: "Local",
					available: true,
					reason: null,
				},
			],
			unavailableOrigins: [],
		});
		api.importConversations
			.mockResolvedValueOnce([
				{ id: "ok", status: "imported", reason: null },
				{
					id: "broken",
					status: "unavailable",
					reason: "The conversation could not be written.",
				},
			])
			.mockResolvedValueOnce([
				{ id: "broken", status: "imported", reason: null },
			]);
		renderQuotas();
		await screen.findAllByText(/latest collection/i);
		await enableImport();
		fireEvent.click(screen.getByRole("button", { name: "Find conversations" }));
		fireEvent.click(
			await screen.findByRole("checkbox", { name: /Good session/ }),
		);
		fireEvent.click(screen.getByRole("checkbox", { name: /Broken session/ }));
		fireEvent.click(
			screen.getByRole("button", { name: "Import selected conversations" }),
		);
		fireEvent.click(screen.getByRole("button", { name: "Confirm import" }));
		expect(
			await screen.findByText(
				/Unavailable: Broken session — The conversation could not be written/,
			),
		).toBeVisible();
		fireEvent.click(
			screen.getByRole("button", { name: "Retry unavailable conversations" }),
		);
		await waitFor(() =>
			expect(api.importConversations).toHaveBeenCalledTimes(2),
		);
		expect(api.importConversations).toHaveBeenLastCalledWith(
			"default",
			"work",
			["broken"],
		);
	});

	it("EC5 keeps the switch available when the whole import call fails", async () => {
		twoAccounts();
		api.listConversations.mockResolvedValue({
			sessions: [
				{
					id: "one",
					title: "Only session",
					origin: "Local",
					available: true,
					reason: null,
				},
			],
			unavailableOrigins: [],
		});
		api.importConversations.mockRejectedValue("storage_unavailable");
		renderQuotas();
		await screen.findAllByText(/latest collection/i);
		await enableImport();
		fireEvent.click(screen.getByRole("button", { name: "Find conversations" }));
		fireEvent.click(
			await screen.findByRole("checkbox", { name: /Only session/ }),
		);
		fireEvent.click(
			screen.getByRole("button", { name: "Import selected conversations" }),
		);
		fireEvent.click(screen.getByRole("button", { name: "Confirm import" }));
		expect(await screen.findByRole("alert")).toHaveTextContent(
			/could not finish/i,
		);
		expect(
			screen.getByRole("button", { name: "Open destination account" }),
		).toBeVisible();
		fireEvent.click(
			screen.getByRole("button", { name: "Retry unavailable conversations" }),
		);
		await waitFor(() =>
			expect(api.importConversations).toHaveBeenCalledTimes(2),
		);
		expect(api.importConversations).toHaveBeenLastCalledWith(
			"default",
			"work",
			["one"],
		);
	});

	// --- Edge case 6: import disabled or cancelled ---------------------------------------------------------

	it("EC6 leaves the import off by default: no listing, no import, and the plain switch works", async () => {
		twoAccounts();
		renderQuotas();
		await screen.findAllByText(/latest collection/i);
		expect(api.listConversations).not.toHaveBeenCalled();
		expect(api.importConversations).not.toHaveBeenCalled();
		expect(
			screen.queryByRole("button", { name: "Find conversations" }),
		).toBeNull();
		fireEvent.click(
			await screen.findByRole("button", { name: "Open Work (work)" }),
		);
		await waitFor(() => expect(api.openProfile).toHaveBeenCalledWith("work"));
	});
	it("adds an isolated opening to the default account without creating another quota row", async () => {
		api.list.mockResolvedValue([
			profile("default", historical, true),
			profile("draft"),
		]);
		api.link.mockResolvedValue(profile("draft", historical, false, true));
		renderQuotas();
		fireEvent.click(
			await screen.findByRole("button", { name: "Confirm account" }),
		);
		const isolated = await screen.findByRole("button", {
			name: "Open Personal (draft)",
		});
		expect(
			screen.getAllByRole("button", { name: "Refresh quota" }),
		).toHaveLength(1);
		expect(
			screen.getByRole("button", { name: "Open Personal (default)" }),
		).toBeVisible();
		await waitFor(() => expect(isolated).toBeEnabled());
		fireEvent.click(isolated);
		await waitFor(() => expect(api.openProfile).toHaveBeenCalledWith("draft"));
		expect(api.refresh).toHaveBeenCalledTimes(1);
		expect(api.refresh).toHaveBeenCalledWith("default");
	});
	it("binds the default account without collecting", async () => {
		renderQuotas();
		fireEvent.click(
			await screen.findByRole("button", { name: /link desktop account/i }),
		);
		expect(
			await screen.findByRole("region", { name: "Personal (default)" }),
		).toBeInTheDocument();
		expect(api.link).toHaveBeenCalledWith("default");
		expect(api.refresh).not.toHaveBeenCalled();
	});
	it("identifies the keyring when linking fails to unlock the session", async () => {
		api.link.mockRejectedValueOnce("keyring_unavailable");
		renderQuotas();
		fireEvent.click(
			await screen.findByRole("button", { name: /link desktop account/i }),
		);
		expect(await screen.findByRole("alert")).toHaveTextContent(/secret-tool/i);
	});
	it("opens the selected linked profile and prevents a second switch while it is starting", async () => {
		const work = {
			...historical,
			account: { display_name: "Work", email: null },
		};
		api.list.mockResolvedValue([
			profile("default", historical, true),
			profile("work", work),
		]);
		api.refresh.mockImplementation(async (id: string) =>
			result("updated", id === "work" ? work : historical),
		);
		let finish!: () => void;
		api.openProfile.mockReturnValue(
			new Promise<void>((resolve) => {
				finish = resolve;
			}),
		);
		renderQuotas();
		await waitFor(() =>
			expect(screen.getAllByText(/Latest collection/)).toHaveLength(2),
		);
		fireEvent.click(
			await screen.findByRole("button", { name: "Open Work (work)" }),
		);
		fireEvent.click(
			screen.getByRole("button", { name: "Open Personal (default)" }),
		);
		await waitFor(() => expect(api.openProfile).toHaveBeenCalledTimes(1));
		expect(api.openProfile).toHaveBeenCalledWith("work");
		expect(screen.getAllByText(/Latest collection/)).toHaveLength(2);
		finish();
		await waitFor(() =>
			expect(
				screen.getByRole("button", { name: "Open Personal (default)" }),
			).toBeEnabled(),
		);
		fireEvent.click(
			screen.getByRole("button", { name: "Open Personal (default)" }),
		);
		await waitFor(() => expect(api.openProfile).toHaveBeenCalledTimes(2));
		expect(api.openProfile).toHaveBeenLastCalledWith("default");
	});
	it("disables opening a profile while its quota refresh is in progress", async () => {
		let finish!: (value: ReturnType<typeof result>) => void;
		api.list.mockResolvedValue([profile("work", historical)]);
		api.refresh.mockReturnValue(
			new Promise((resolve) => {
				finish = resolve;
			}),
		);
		renderQuotas();
		expect(
			await screen.findByRole("button", { name: "Open Personal (work)" }),
		).toBeDisabled();
		expect(api.openProfile).not.toHaveBeenCalled();
		finish(result("updated"));
	});
	it("explains that Claude Desktop must be closed when opening a profile", async () => {
		const work = {
			...historical,
			account: { display_name: "Work", email: null },
		};
		api.openProfile.mockRejectedValueOnce("desktop_running");
		api.list.mockResolvedValue([profile("work", work)]);
		api.refresh.mockResolvedValue(result("updated", work));
		renderQuotas();
		fireEvent.click(
			await screen.findByRole("button", { name: "Open Work (work)" }),
		);
		expect(await screen.findByRole("alert")).toHaveTextContent(
			/close Claude Desktop/i,
		);
	});
	it("does not offer opening for an unlinked pending profile", async () => {
		api.list.mockResolvedValue([profile("draft")]);
		renderQuotas();
		await screen.findByText("Sign-in pending");
		const pendingRow = screen.getByRole("region", {
			name: "draft",
		});
		expect(
			within(pendingRow)
				.getAllByRole("button")
				.map((button) => button.textContent),
		).toEqual(["Open login", "Confirm account"]);
	});
	it("explains how to recover when a linked profile is no longer available", async () => {
		api.openProfile.mockRejectedValueOnce("profile_not_found");
		api.list.mockResolvedValue([profile("work", historical)]);
		renderQuotas();
		fireEvent.click(
			await screen.findByRole("button", { name: "Open Personal (work)" }),
		);
		expect(await screen.findByRole("alert")).toHaveTextContent(
			/reopen the accounts screen/i,
		);
	});
	it("offers a new sign-in when the linked profile session expires", async () => {
		api.openProfile.mockRejectedValueOnce("unauthenticated");
		api.list.mockResolvedValue([profile("work", historical)]);
		renderQuotas();
		await screen.findByText(/Latest collection/);
		fireEvent.click(
			await screen.findByRole("button", { name: "Open Personal (work)" }),
		);
		expect(await screen.findByRole("alert")).toHaveTextContent(
			/use open login/i,
		);
		expect(screen.getByRole("button", { name: "Open login" })).toBeVisible();
	});
	it("directs the user to sign in to the default session through Claude Desktop", async () => {
		api.openProfile.mockRejectedValueOnce("unauthenticated");
		api.list.mockResolvedValue([profile("default", historical, true)]);
		renderQuotas();
		await screen.findByText(/Latest collection/);
		fireEvent.click(
			await screen.findByRole("button", { name: "Open Personal (default)" }),
		);
		expect(await screen.findByRole("alert")).toHaveTextContent(
			/sign in through the default Claude Desktop window/i,
		);
	});
	it("allows retrying a linked profile after a launch failure", async () => {
		api.openProfile.mockRejectedValueOnce("source_unavailable");
		api.list.mockResolvedValue([profile("work", historical)]);
		renderQuotas();
		await screen.findByText(/Latest collection/);
		fireEvent.click(
			await screen.findByRole("button", { name: "Open Personal (work)" }),
		);
		expect(await screen.findByRole("alert")).toHaveTextContent(
			/could not start Claude Desktop/i,
		);
		fireEvent.click(
			screen.getByRole("button", { name: "Open Personal (work)" }),
		);
		await waitFor(() => expect(api.openProfile).toHaveBeenCalledTimes(2));
		expect(screen.queryByRole("alert")).not.toBeInTheDocument();
	});
	it("creates an isolated draft, opens login and confirms only when requested", async () => {
		renderQuotas();
		const addButton = screen.getByRole("button", { name: /add account/i });
		await waitFor(() => expect(addButton).toBeEnabled());
		fireEvent.click(addButton);
		await waitFor(() => expect(api.open).toHaveBeenCalledWith("new"));
		expect(api.link).not.toHaveBeenCalled();
		api.link.mockResolvedValue(profile("new", historical));
		fireEvent.click(
			await screen.findByRole("button", { name: /confirm account/i }),
		);
		expect(
			await screen.findByRole("region", { name: "Personal (new)" }),
		).toBeInTheDocument();
		expect(api.link).toHaveBeenCalledWith("new");
		expect(api.refresh).not.toHaveBeenCalled();
	});
	it("keeps a draft when login fails and allows resuming", async () => {
		api.open.mockRejectedValueOnce("source_unavailable");
		renderQuotas();
		const addButton = screen.getByRole("button", { name: /add account/i });
		await waitFor(() => expect(addButton).toBeEnabled());
		fireEvent.click(addButton);
		expect(await screen.findByRole("alert")).toBeInTheDocument();
		fireEvent.click(screen.getByRole("button", { name: /open login/i }));
		await waitFor(() => expect(api.open).toHaveBeenCalledTimes(2));
		expect(api.create).toHaveBeenCalledTimes(1);
	});
	it("restores drafts on entry and displays duplicate identity errors", async () => {
		api.list.mockResolvedValue([
			profile("default", empty, true),
			profile("draft"),
		]);
		api.link.mockRejectedValue("duplicate_account");
		renderQuotas();
		fireEvent.click(
			await screen.findByRole("button", { name: /confirm account/i }),
		);
		expect(await screen.findByRole("alert")).toHaveTextContent(/already/i);
		expect(api.open).not.toHaveBeenCalled();
	});
	it("refreshes accounts independently and preserves historical partial values after failure", async () => {
		const work = {
			...historical,
			account: { display_name: "Work", email: null },
		};
		api.list.mockResolvedValue([
			profile("default", historical, true),
			profile("work", work),
		]);
		api.refresh.mockImplementation(async (id: string) =>
			id === "default"
				? result("failed", { ...historical, error: "identity_mismatch" })
				: result("updated", work),
		);
		renderQuotas();
		expect(await screen.findByText(/identity/i)).toBeInTheDocument();
		expect(
			await screen.findByRole("region", { name: "Work (work)" }),
		).toBeInTheDocument();
		expect(screen.getByText(/historical/i)).toBeInTheDocument();
		const groups = screen.getAllByRole("group", { name: /5 hour/i });
		expect(within(groups[0]).getByText("0%")).toBeInTheDocument();
		expect(within(groups[0]).getByText(/unavailable/i)).toBeInTheDocument();
		expect(api.refresh).toHaveBeenCalledWith("default");
		expect(api.refresh).toHaveBeenCalledWith("work");
	});
	it("refreshes all only on entry and explicit action without polling", async () => {
		api.list.mockResolvedValue([
			profile("default", historical, true),
			profile("work", {
				...historical,
				account: { display_name: "Work", email: null },
			}),
		]);
		api.refresh.mockImplementation(async (id: string) =>
			result(
				"wait",
				id === "work"
					? { ...historical, account: { display_name: "Work", email: null } }
					: historical,
				30,
			),
		);
		renderQuotas();
		await waitFor(() => expect(api.refresh).toHaveBeenCalledTimes(2));
		fireEvent.focus(window);
		await new Promise((resolve) => setTimeout(resolve, 20));
		expect(api.refresh).toHaveBeenCalledTimes(2);
		expect(screen.getAllByText(/wait.*30/i)).toHaveLength(2);
		fireEvent.click(screen.getByRole("button", { name: /refresh all/i }));
		await waitFor(() => expect(api.refresh).toHaveBeenCalledTimes(4));
	});
	it("offers isolated signing in again after expiry without opening login automatically", async () => {
		api.list.mockResolvedValue([
			profile("expired", { ...historical, error: "unauthenticated" }),
		]);
		api.refresh.mockResolvedValue(
			result("failed", { ...historical, error: "unauthenticated" }),
		);
		renderQuotas();
		expect(await screen.findByRole("alert")).toHaveTextContent(/sign in/i);
		expect(api.open).not.toHaveBeenCalled();
		expect(
			screen.getByRole("button", { name: "Open Personal (expired)" }),
		).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: /open login/i }));
		await waitFor(() => expect(api.open).toHaveBeenCalledWith("expired"));
	});
	it("does not queue a second refresh for an in-flight account", async () => {
		let finish!: (value: ReturnType<typeof result>) => void;
		api.list.mockResolvedValue([profile("default", historical, true)]);
		api.refresh.mockReturnValue(
			new Promise((resolve) => {
				finish = resolve;
			}),
		);
		renderQuotas();
		await waitFor(() => expect(api.refresh).toHaveBeenCalledTimes(1));
		fireEvent.click(screen.getByRole("button", { name: /refresh all/i }));
		expect(api.refresh).toHaveBeenCalledTimes(1);
		finish(result("updated"));
		await screen.findByText(/latest collection/i);
	});
});

describe("Claude Desktop preferences", () => {
	const theme = "ui.theme";
	const other = "mcp:utility";
	type PreviewDestination = DesktopPreferencePreview["destinations"][number];
	const item = (
		fieldId: string,
		current = "dark",
		proposed = "light",
	): PreviewDestination["items"][number] => ({
		fieldId,
		current,
		proposed,
		availability: "available",
		exception: false,
		reason: null,
	});
	const destination = (
		destinationId: string,
		items = [
			item(theme),
			item(other, "Masked configuration", "Masked configuration"),
		],
	): PreviewDestination => ({ destinationId, items, reason: null });
	const review = (
		destinations = [destination("work"), destination("personal")],
		reviewId = "review-1",
	) => ({ reviewId, destinations, versions: [] });
	const destinationResult = (
		destinationId: string,
	): DesktopPreferenceApply["destinations"][number] => ({
		destinationId,
		status: "applied",
		applied: [theme],
		stale: [],
		conflicts: [],
		reason: null,
	});
	const button = (name: string) => screen.getByRole("button", { name });
	const check = (name: string) => screen.getByRole("checkbox", { name });
	const start = async () => {
		renderQuotas();
		await screen.findByRole("combobox", { name: "Reference profile" });
	};
	const preview = async () => {
		await start();
		fireEvent.click(check("Select all destinations"));
		fireEvent.click(button("Preview changes"));
		return await screen.findByRole("region", { name: "Preferences preview" });
	};
	const selectAndConfirm = (scope: HTMLElement, name = theme) => {
		fireEvent.click(within(scope).getByRole("checkbox", { name }));
		fireEvent.click(button("Apply selected changes"));
		expect(
			screen.getByRole("dialog", { name: "Confirm preference changes" }),
		).toHaveTextContent(/close Claude Desktop/i);
		expect(api.applyPreferences).not.toHaveBeenCalled();
		fireEvent.click(button("Confirm Desktop is closed and apply"));
	};
	beforeEach(() => {
		api.list.mockResolvedValue([
			profile("default", historical, true),
			profile("work", {
				...historical,
				account: { display_name: "Work", email: null },
			}),
			profile("personal"),
			profile("shared", empty, false, true),
		]);
		api.refresh.mockImplementation(async (id: string) =>
			result(
				"updated",
				id === "work"
					? { ...historical, account: { display_name: "Work", email: null } }
					: historical,
			),
		);
		api.previewPreferences.mockReset().mockResolvedValue(review());
		api.setPreferenceException.mockReset().mockResolvedValue(null);
		api.applyPreferences.mockReset().mockResolvedValue({
			operationId: "operation-1",
			destinations: [destinationResult("work")],
		});
		api.undoPreferences.mockReset();
	});

	it("EC1 shows current and proposed values and applies only selected items in reviewed destinations", async () => {
		const panel = await preview();
		expect(api.previewPreferences).toHaveBeenCalledWith("default", [
			"work",
			"personal",
			"shared",
		]);
		const work = within(panel).getByRole("group", { name: /Work/ });
		expect(work).toHaveTextContent(/Current: dark.*Proposed: light/);
		selectAndConfirm(work);
		expect(await screen.findByText("Applied: ui.theme")).toBeVisible();
		expect(api.applyPreferences).toHaveBeenCalledExactlyOnceWith("review-1", {
			work: [theme],
		});
	});

	it("EC2 preserves local and unchanged items and changes an exception only on explicit save", async () => {
		api.previewPreferences.mockResolvedValueOnce(
			review([
				{
					...destination("work"),
					items: [
						{ ...item(theme), exception: true },
						{
							...item(other),
							availability: "unchanged",
							reason: "Only in this destination",
						},
					],
				},
			]),
		);
		const panel = await preview();
		expect(within(panel).getByRole("checkbox", { name: theme })).toBeDisabled();
		expect(within(panel).getByRole("checkbox", { name: other })).toBeDisabled();
		expect(within(panel).getByText(/Only in this destination/)).toBeVisible();
		expect(api.setPreferenceException).not.toHaveBeenCalled();
		fireEvent.click(
			within(panel).getByRole("button", {
				name: `Remove exception for ${theme}`,
			}),
		);
		await waitFor(() =>
			expect(api.previewPreferences).toHaveBeenCalledTimes(2),
		);
		expect(api.setPreferenceException).toHaveBeenCalledExactlyOnceWith(
			"review-1",
			"work",
			theme,
			false,
		);
		expect(api.applyPreferences).not.toHaveBeenCalled();
	});

	it("EC3 renders redacted summaries and blocks an MCP with literal credentials", async () => {
		api.previewPreferences.mockResolvedValueOnce(
			review([
				destination("work", [
					{
						...item(other, "Masked configuration", "Redacted"),
						availability: "blocked",
						reason: "Literal credential",
					},
				]),
			]),
		);
		const panel = await preview();
		expect(within(panel).getByText(/Proposed: Redacted/)).toBeVisible();
		expect(within(panel).getByText(/Literal credential/)).toBeVisible();
		expect(within(panel).getByRole("checkbox", { name: other })).toBeDisabled();
		expect(button("Apply selected changes")).toBeDisabled();
	});

	it("EC4 explains an incompatible destination and demands fresh review for a stale or open Desktop rejection", async () => {
		api.previewPreferences.mockResolvedValueOnce(
			review([
				destination("work"),
				{ destinationId: "personal", items: [], reason: "Incompatible format" },
			]),
		);
		api.applyPreferences.mockResolvedValueOnce({
			operationId: "operation-1",
			destinations: [
				{
					...destinationResult("work"),
					status: "rejected",
					applied: [],
					stale: [theme],
					reason: "Claude Desktop is open",
				},
			],
		});
		const panel = await preview();
		expect(within(panel).getByText("Incompatible format")).toBeVisible();
		selectAndConfirm(within(panel).getByRole("group", { name: /Work/ }));
		expect(await screen.findByText("Claude Desktop is open")).toBeVisible();
		expect(screen.getByText(`Needs a new preview: ${theme}`)).toBeVisible();
		fireEvent.click(button("Preview again for Work (work)"));
		await waitFor(() =>
			expect(api.previewPreferences).toHaveBeenLastCalledWith("default", [
				"work",
			]),
		);
		expect(api.applyPreferences).toHaveBeenCalledTimes(1);
	});

	it("EC5 keeps completed destinations and reports rollback or pending recovery per destination", async () => {
		api.previewPreferences.mockResolvedValueOnce(
			review([
				destination("work"),
				destination("personal"),
				destination("shared"),
			]),
		);
		api.applyPreferences.mockResolvedValueOnce({
			operationId: "operation-1",
			destinations: [
				destinationResult("work"),
				{
					...destinationResult("personal"),
					status: "rolled_back",
					applied: [],
				},
				{
					...destinationResult("shared"),
					status: "recovery_pending",
					applied: [],
				},
			],
		});
		const panel = await preview();
		for (const checkbox of within(panel).getAllByRole("checkbox", {
			name: theme,
		}))
			fireEvent.click(checkbox);
		fireEvent.click(button("Apply selected changes"));
		fireEvent.click(button("Confirm Desktop is closed and apply"));
		expect(await screen.findByText("Applied: ui.theme")).toBeVisible();
		expect(screen.getByText("Rolled back")).toBeVisible();
		expect(screen.getByText("Recovery pending")).toBeVisible();
		expect(button("Undo for Work (work)")).toBeEnabled();
	});

	it("EC6 undoes only the selected destination and explains fields preserved due to conflicts", async () => {
		api.undoPreferences.mockResolvedValueOnce({
			restored: [theme],
			conflicts: [other],
		});
		const panel = await preview();
		selectAndConfirm(within(panel).getByRole("group", { name: /Work/ }));
		fireEvent.click(
			await screen.findByRole("button", { name: "Undo for Work (work)" }),
		);
		expect(await screen.findByText(`Restored: ${theme}`)).toBeVisible();
		expect(
			screen.getByText(`Not restored due to conflicts: ${other}`),
		).toBeVisible();
		expect(api.undoPreferences).toHaveBeenCalledExactlyOnceWith(
			"operation-1",
			"work",
		);
	});

	it("invalidates the preview when the reference changes with the same destination", async () => {
		const profiles = [
			profile("default", empty, true),
			profile("work"),
			profile("personal"),
		];
		api.previewPreferences.mockResolvedValueOnce(review([destination("work")]));
		const { result: state } = renderHook(() =>
			useDesktopPreferences({ profiles, switching: false }),
		);
		act(() => state.current.preview("default", ["work"]));
		await waitFor(() =>
			expect(state.current.currentReview?.reviewId).toBe("review-1"),
		);
		act(() => {
			state.current.setSelection({ work: [theme] });
			state.current.setConfirming(true);
			state.current.setReference("personal");
		});
		expect(state.current.referenceId).toBe("personal");
		expect(state.current.selectedDestinations).toEqual(["work"]);
		act(() => state.current.apply());
		expect(state.current.currentReview).toBeNull();
		expect(state.current.confirming).toBe(false);
		expect(api.applyPreferences).not.toHaveBeenCalled();
	});

	it("invalidates the preview when a destination is added", async () => {
		const profiles = [
			profile("default", empty, true),
			profile("work"),
			profile("personal"),
		];
		api.previewPreferences.mockResolvedValueOnce(review([destination("work")]));
		const { result: state } = renderHook(() =>
			useDesktopPreferences({ profiles, switching: false }),
		);
		act(() => state.current.preview("default", ["work"]));
		await waitFor(() =>
			expect(state.current.currentReview?.reviewId).toBe("review-1"),
		);
		act(() => state.current.setDestinations(["work", "personal"]));
		expect(state.current.currentReview).toBeNull();
	});

	it("offers only the latest undo per destination and preserves the other results", async () => {
		api.previewPreferences
			.mockResolvedValueOnce(review())
			.mockResolvedValueOnce(review([destination("work")], "review-2"));
		api.applyPreferences
			.mockResolvedValueOnce({
				operationId: "operation-1",
				destinations: [
					destinationResult("work"),
					destinationResult("personal"),
				],
			})
			.mockResolvedValueOnce({
				operationId: "operation-2",
				destinations: [{ ...destinationResult("work"), applied: [other] }],
			});
		api.undoPreferences.mockResolvedValueOnce({
			restored: [other],
			conflicts: [],
		});
		const first = await preview();
		for (const checkbox of within(first).getAllByRole("checkbox", {
			name: theme,
		})) {
			fireEvent.click(checkbox);
		}
		fireEvent.click(button("Apply selected changes"));
		fireEvent.click(button("Confirm Desktop is closed and apply"));
		expect(
			await screen.findByRole("button", { name: "Undo for personal" }),
		).toBeEnabled();
		fireEvent.click(check("Select all destinations"));
		fireEvent.click(check("Work (work)"));
		fireEvent.click(button("Preview changes"));
		const second = await screen.findByRole("region", {
			name: "Preferences preview",
		});
		fireEvent.click(within(second).getByRole("checkbox", { name: other }));
		fireEvent.click(button("Apply selected changes"));
		fireEvent.click(button("Confirm Desktop is closed and apply"));
		expect(await screen.findByText(`Applied: ${other}`)).toBeVisible();
		fireEvent.click(button("Undo for Work (work)"));
		expect(await screen.findByText(`Restored: ${other}`)).toBeVisible();
		expect(api.undoPreferences).toHaveBeenCalledExactlyOnceWith(
			"operation-2",
			"work",
		);
		expect(
			screen.queryByRole("button", { name: "Undo for Work (work)" }),
		).not.toBeInTheDocument();
		expect(button("Undo for personal")).toBeEnabled();
	});

	it("EC7 never writes when changing reference, selecting destinations, cancelling, or switching accounts", async () => {
		api.previewPreferences.mockResolvedValueOnce(
			review([destination("personal"), destination("shared")]),
		);
		await start();
		const reference = screen.getByRole("combobox", {
			name: "Reference profile",
		});
		fireEvent.change(reference, { target: { value: "work" } });
		expect(check("Select all destinations")).toBeEnabled();
		fireEvent.click(check("Select all destinations"));
		fireEvent.click(button("Preview changes"));
		await screen.findByRole("region", { name: "Preferences preview" });
		expect(api.previewPreferences).toHaveBeenCalledExactlyOnceWith("work", [
			"personal",
			"shared",
		]);
		fireEvent.click(button("Cancel preference review"));
		fireEvent.click(button("Open Work (work)"));
		await waitFor(() => expect(api.openProfile).toHaveBeenCalledWith("work"));
		expect(api.applyPreferences).not.toHaveBeenCalled();
		expect(api.setPreferenceException).not.toHaveBeenCalled();
		expect(api.undoPreferences).not.toHaveBeenCalled();
	});
});
