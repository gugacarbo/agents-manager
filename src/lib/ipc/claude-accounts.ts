import { listen } from "@tauri-apps/api/event";
import { z } from "zod";
import {
	type AccountUsage_Serialize,
	commands,
	type QuotaIconPlan,
	type QuotaTone,
	type QuotaTrackTone,
	type SwitcherAccount_Serialize,
	type SwitcherError,
	type SwitcherStateView_Serialize,
} from "@/bindings/tauri";
import { isTauriRuntime } from "@/lib/ipc/agents";
import { formatCoreError } from "@/lib/ipc/ipc-errors";

export type {
	AccountUsage_Serialize,
	QuotaIconPlan,
	QuotaTone,
	QuotaTrackTone,
	SwitcherAccount_Serialize,
	SwitcherError,
	SwitcherStateView_Serialize,
};

const quotaToneSchema = z.enum([
	"normal",
	"warning",
	"critical",
	"offline",
]) satisfies z.ZodType<QuotaTone>;

const quotaTrackToneSchema = z.enum([
	"neutral",
	"warning",
	"critical",
	"bottleneck",
	"offline",
]) satisfies z.ZodType<QuotaTrackTone>;

const quotaIconPlanSchema = z.object({
	outerPct: z.number().nullable(),
	outerTone: quotaToneSchema,
	outerTrackTone: quotaTrackToneSchema,
	innerPct: z.number().nullable(),
	innerTone: quotaToneSchema,
	innerTrackTone: quotaTrackToneSchema,
	showExclamation: z.boolean(),
	offline: z.boolean(),
}) satisfies z.ZodType<QuotaIconPlan>;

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
		"Could not access the Linux keyring. Unlock it and check that secret-tool is installed.",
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
		throw formatCoreError(err);
	}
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
): Promise<SwitcherStateView_Serialize> {
	return invokeSwitcherState(() =>
		commands.refreshClaudeDesktopQuotas(accountId),
	);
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
