import { listen } from "@tauri-apps/api/event";
import { z } from "zod";
import {
	type AccountUsage_Serialize,
	commands,
	type SwitcherAccount_Serialize,
	type SwitcherError,
	type SwitcherStateView_Serialize,
} from "@/bindings/tauri";
import { isTauriRuntime } from "@/lib/ipc/agents";
import { formatCoreError } from "@/lib/ipc/ipc-errors";
import { quotaIconPlanSchema } from "@/lib/ipc/quota-icon-plan";

export type { QuotaIconPlan } from "@/lib/ipc/quota-icon-plan";
export type {
	AccountUsage_Serialize,
	SwitcherAccount_Serialize,
	SwitcherError,
	SwitcherStateView_Serialize,
};

/** Canonical query key for the Claude switcher state query. */
export const claudeSwitcherQueryKey = ["claude-switcher-state"] as const;

const accountUsageSchema = z.object({
	session: z.number().nullable(),
	sessionReset: z.string().nullable(),
	weekly: z.number().nullable(),
	weeklyReset: z.string().nullable(),
	checkedAt: z.string(),
}) satisfies z.ZodType<AccountUsage_Serialize>;

const switcherAccountSchema = z.object({
	uuid: z.string(),
	orgUuid: z.string(),
	displayName: z.string(),
	email: z.string(),
	plan: z.string(),
	active: z.boolean(),
	usage: accountUsageSchema.nullable(),
	problem: z.string().nullable(),
	quotaIcon: quotaIconPlanSchema,
}) satisfies z.ZodType<SwitcherAccount_Serialize>;

const switcherStateSchema = z.object({
	accounts: switcherAccountSchema.array(),
	activeAccountId: z.string().nullable(),
	sshImport: z.boolean(),
	lastSwitchAt: z.string().nullable(),
	desktopRunning: z.boolean(),
}) satisfies z.ZodType<SwitcherStateView_Serialize>;

const SWITCHER_ERROR_MESSAGES = {
	storageUnavailable:
		"Local account storage is unavailable. Check access to the app data directory.",
	keyringUnavailable:
		"Could not access the system keyring. Unlock it and try again.",
	operationInProgress:
		"Another Claude Desktop account operation is already in progress. Try again shortly.",
	accountNotFound:
		"This account is no longer saved. Refresh the list and try again.",
	cannotRemoveActiveAccount:
		"Cannot remove the currently active account. Switch to another account first.",
	profileSnapshotMissing:
		"Saved sign-in snapshot is missing for this account. Remove it and add it again.",
	unauthenticated:
		"No valid Claude Desktop sign-in was found. Sign in to Claude Desktop and try again.",
	rateLimited:
		"Anthropic API rate limit reached. Wait a few minutes before refreshing again.",
	apiUnavailable:
		"Anthropic API is currently unavailable. Check your connection and try again.",
	desktopNotFound: "Could not find the Claude Desktop application.",
	desktopQuitFailed:
		"Claude Desktop did not close in time. Close it manually and try again.",
	desktopLaunchFailed:
		"Could not launch Claude Desktop. Check your installation and try again.",
	invalidConfig: "Claude Desktop configuration is unreadable or invalid.",
	sshImportFailed:
		"Could not import SSH chats. Check your SSH hosts and try again.",
} satisfies Record<SwitcherError, string>;

async function invokeSwitcherState(
	call: () => Promise<unknown>,
): Promise<SwitcherStateView_Serialize> {
	try {
		return switcherStateSchema.parse(await call());
	} catch (err) {
		const formatted = formatCoreError(err);
		// Keep the machine-readable SwitcherError unit when available so
		// callers can branch on it (e.g. operation lock contention).
		if (
			typeof err === "string" &&
			Object.hasOwn(SWITCHER_ERROR_MESSAGES, err)
		) {
			Object.assign(formatted, { code: err });
		}
		throw formatted;
	}
}

function hasSwitcherCode(error: unknown, code: SwitcherError): boolean {
	return (
		typeof error === "object" &&
		error !== null &&
		"code" in error &&
		(error as { code: unknown }).code === code
	);
}

export async function listenClaudeSwitcherStateChanged(
	onChange: (state: SwitcherStateView_Serialize) => void,
) {
	if (!isTauriRuntime()) return;
	return listen("claude-switcher-state-changed", (event) => {
		const state = switcherStateSchema.safeParse(event.payload);
		if (state.success) onChange(state.data);
	});
}

export function getClaudeSwitcherState(): Promise<SwitcherStateView_Serialize> {
	return invokeSwitcherState(() => commands.getClaudeSwitcherState());
}

export function addClaudeDesktopAccount(): Promise<SwitcherStateView_Serialize> {
	return invokeSwitcherState(() => commands.addClaudeDesktopAccount());
}

export function switchClaudeDesktopAccount(
	accountId: string,
): Promise<SwitcherStateView_Serialize> {
	return invokeSwitcherState(() =>
		commands.switchClaudeDesktopAccount(accountId),
	);
}

export function refreshClaudeDesktopQuotas(
	accountId: string | null,
	force: boolean | null = null,
): Promise<SwitcherStateView_Serialize> {
	return invokeSwitcherState(() =>
		commands.refreshClaudeDesktopQuotas(accountId, force),
	);
}

/**
 * Canonical quota query function for the switcher state: refreshes every
 * saved account. When another switcher operation holds the operation lock
 * (switch, add, import…), falls back to the persisted snapshot read instead
 * of failing the query — the next poll/event reconciles.
 */
export async function refreshAllClaudeSwitcherQuotas(
	force: boolean | null = null,
): Promise<SwitcherStateView_Serialize> {
	try {
		return await refreshClaudeDesktopQuotas(null, force);
	} catch (error) {
		if (hasSwitcherCode(error, "operationInProgress")) {
			return getClaudeSwitcherState();
		}
		throw error;
	}
}

export function importClaudeDesktopChats(): Promise<SwitcherStateView_Serialize> {
	return invokeSwitcherState(() => commands.importClaudeDesktopChats());
}

export function setClaudeSshImport(
	enabled: boolean,
): Promise<SwitcherStateView_Serialize> {
	return invokeSwitcherState(() => commands.setClaudeSshImport(enabled));
}

export function removeClaudeDesktopAccount(
	accountId: string,
): Promise<SwitcherStateView_Serialize> {
	return invokeSwitcherState(() =>
		commands.removeClaudeDesktopAccount(accountId),
	);
}

export function switcherErrorMessage(err: unknown, fallback: string): string {
	if (err instanceof z.ZodError) {
		return fallback;
	}
	const code =
		typeof err === "string" ? err : err instanceof Error ? err.message : null;
	if (code !== null && Object.hasOwn(SWITCHER_ERROR_MESSAGES, code)) {
		return SWITCHER_ERROR_MESSAGES[code as SwitcherError];
	}
	const formatted = formatCoreError(err).message;
	if (!formatted || formatted === "Unknown IPC error") {
		return fallback || formatted;
	}
	return formatted;
}
