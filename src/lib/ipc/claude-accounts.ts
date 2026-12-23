import { listen } from "@tauri-apps/api/event";
import { z } from "zod";
import {
	type AccountUsage_Serialize,
	commands,
	type SwitcherAccount_Serialize,
	type SwitcherError,
	type SwitcherStateView_Serialize,
	type SyncIssue,
	type SyncIssueCode,
} from "@/bindings/tauri";
import { isTauriRuntime } from "@/lib/ipc/agents";
import {
	formatCoreError,
	invalidIpcDataMessage,
	SWITCHER_ERROR_MESSAGES,
} from "@/lib/ipc/ipc-errors";
import { quotaIconPlanSchema } from "@/lib/ipc/quota-icon-plan";

export type { QuotaIconPlan } from "@/lib/ipc/quota-icon-plan";
export type {
	AccountUsage_Serialize,
	SwitcherAccount_Serialize,
	SwitcherError,
	SwitcherStateView_Serialize,
	SyncIssueCode,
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
	problem: z.enum(["signedOut", "quotaTokenExpired"]).nullable(),
	quotaIcon: quotaIconPlanSchema,
}) satisfies z.ZodType<SwitcherAccount_Serialize>;

const syncIssueSchema = z.object({
	code: z.enum([
		"chats",
		"projects",
		"archivedIndex",
		"sshChats",
		"sshHost",
		"chatCleanup",
		"desktopOpen",
	]),
	path: z.string(),
}) satisfies z.ZodType<SyncIssue>;

const switcherStateSchema = z.object({
	accounts: switcherAccountSchema.array(),
	activeAccountId: z.string().nullable(),
	sshImport: z.boolean(),
	lastSwitchAt: z.string().nullable(),
	desktopRunning: z.boolean(),
	persistFailed: z.boolean().default(false),
	relaunchFailed: z.boolean().default(false),
	syncIssues: syncIssueSchema.array().default([]),
}) satisfies z.ZodType<SwitcherStateView_Serialize>;

// SWITCHER_ERROR_MESSAGES lives in ipc-errors.ts (canonical, reused by formatCoreErrorMessage).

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
	if (
		err instanceof z.ZodError ||
		(err instanceof Error && err.message === invalidIpcDataMessage())
	) {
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
