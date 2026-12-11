import { z } from "zod";
import { commands } from "@/bindings/tauri";
import { formatCoreError } from "@/lib/ipc/ipc-errors";
import { quotaIconPlanSchema } from "@/lib/ipc/quota-icon-plan";

const quotaWindowSchema = z.object({
	usedPercent: z.number(),
	windowDurationMins: z.number().nullable(),
	resetsAt: z.number().nullable(),
});

const quotaGroupSchema = z.object({
	id: z.string(),
	name: z.string().nullable(),
	primary: quotaWindowSchema.nullable(),
	secondary: quotaWindowSchema.nullable(),
});

const quotaSnapshotSchema = z.object({
	fetchedAt: z.string(),
	groups: quotaGroupSchema.array(),
});

const accountViewSchema = z.object({
	id: z.string(),
	email: z.string().nullable(),
	plan: z.string().nullable(),
	status: z.enum(["ready", "loginRequired", "unavailable"]),
	quota: quotaSnapshotSchema.nullable(),
	quotaIcon: quotaIconPlanSchema,
	stale: z.boolean(),
	error: z.string().nullable(),
});

const loginAttemptSchema = z.object({
	attemptId: z.string(),
	authUrl: z.string().url(),
});

const identitySchema = z.object({
	email: z.string().nullable(),
	plan: z.string().nullable(),
	workspaceId: z.string().nullable(),
});

const loginCompletionSchema = z.discriminatedUnion("status", [
	z.object({ status: z.literal("pending") }),
	z.object({ status: z.literal("completed"), account: accountViewSchema }),
	z.object({
		status: z.literal("confirmationRequired"),
		candidate: identitySchema,
	}),
	z.object({ status: z.literal("failed"), message: z.string() }),
]);

export type CodexQuotaWindow = z.infer<typeof quotaWindowSchema>;
export type CodexQuotaGroup = z.infer<typeof quotaGroupSchema>;
export type CodexAccountView = z.infer<typeof accountViewSchema>;
export type CodexIdentity = z.infer<typeof identitySchema>;
export type CodexLoginAttempt = z.infer<typeof loginAttemptSchema>;
export type CodexLoginCompletion = z.infer<typeof loginCompletionSchema>;

/** Canonical query key for the Codex accounts + quotas query. */
export const codexAccountsQueryKey = ["codex-accounts"] as const;

function normalizeIpcError(error: unknown): Error {
	return formatCoreError(error);
}

export async function getCodexAccounts(): Promise<CodexAccountView[]> {
	try {
		return z.array(accountViewSchema).parse(await commands.getCodexAccounts());
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

export async function startCodexLogin(
	reconnectAccountId: string | null,
): Promise<CodexLoginAttempt> {
	try {
		return loginAttemptSchema.parse(
			await commands.startCodexLogin(reconnectAccountId),
		);
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

export async function completeCodexLogin(
	attemptId: string,
	confirmIdentity: boolean,
): Promise<CodexLoginCompletion> {
	try {
		return loginCompletionSchema.parse(
			await commands.completeCodexLogin(attemptId, confirmIdentity),
		);
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

export async function cancelCodexLogin(attemptId: string): Promise<void> {
	try {
		await commands.cancelCodexLogin(attemptId);
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

export async function refreshCodexAccountQuotas(
	accountId: string,
	force: boolean | null = null,
): Promise<CodexAccountView> {
	try {
		return accountViewSchema.parse(
			await commands.refreshCodexAccountQuotas(accountId, force),
		);
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

export async function refreshAllCodexAccountQuotas(
	force: boolean | null = null,
): Promise<CodexAccountView[]> {
	try {
		return z
			.array(accountViewSchema)
			.parse(await commands.refreshAllCodexAccountQuotas(force));
	} catch (error) {
		throw normalizeIpcError(error);
	}
}
