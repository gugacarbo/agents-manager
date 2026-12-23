import { z } from "zod";
import {
	commands,
	type MetaAccount_Serialize,
	type MetaLoginAttempt as MetaLoginAttemptBinding,
	type MetaLoginCompletion_Serialize,
	type MetaQuotaWindow_Serialize,
	type MetaUsageSnapshot_Serialize,
} from "@/bindings/tauri";
import { i18n } from "@/lib/i18n";
import { formatCoreError } from "@/lib/ipc/ipc-errors";
import { quotaIconPlanSchema } from "@/lib/ipc/quota-icon-plan";

const quotaWindowSchema = z.object({
	usedPercent: z.number().nullable(),
	windowDurationMins: z.number().nullable(),
	resetAt: z.string().nullable(),
}) satisfies z.ZodType<MetaQuotaWindow_Serialize>;

const usageSchema = z.object({
	fetchedAt: z.string(),
	email: z.string().nullable(),
	plan: z.string().nullable(),
	subscriptionActive: z.boolean(),
	billingKind: z.string(),
	fiveHour: quotaWindowSchema.nullable(),
	weekly: quotaWindowSchema.nullable(),
}) satisfies z.ZodType<MetaUsageSnapshot_Serialize>;

const accountSchema = z.object({
	id: z.string(),
	name: z.string(),
	status: z.enum(["ready", "loginRequired", "unavailable"]),
	credentialSource: z.enum(["environment", "secretService", "oAuth"]),
	email: z.string().nullable(),
	usage: usageSchema.nullable(),
	stale: z.boolean(),
	error: z.string().nullable(),
	quotaIcon: quotaIconPlanSchema.optional(),
}) satisfies z.ZodType<MetaAccount_Serialize>;

const loginAttemptSchema = z.object({
	attemptId: z.string(),
	userCode: z.string(),
	verificationUrl: z.string().url(),
}) satisfies z.ZodType<MetaLoginAttemptBinding>;

const loginCompletionSchema = z.discriminatedUnion("status", [
	z.object({ status: z.literal("pending") }),
	z.object({ status: z.literal("completed"), account: accountSchema }),
	z.object({ status: z.literal("failed"), message: z.string() }),
]) satisfies z.ZodType<MetaLoginCompletion_Serialize>;

export type MetaQuotaWindow = z.infer<typeof quotaWindowSchema>;
export type MetaAccount = z.infer<typeof accountSchema>;
export type MetaLoginAttempt = z.infer<typeof loginAttemptSchema>;
export type MetaLoginCompletion = z.infer<typeof loginCompletionSchema>;
export type MetaCredentialInput =
	| { kind: "environment"; variableName: string }
	| { kind: "pasted"; credential: string };

/** Canonical query key for the Meta accounts + usage query. */
export const metaAccountsQueryKey = ["meta-accounts"] as const;

function normalizeIpcError(error: unknown): Error {
	return formatCoreError(error);
}

async function getMetaAccounts(): Promise<MetaAccount[]> {
	try {
		return z.array(accountSchema).parse(await commands.getMetaAccounts());
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

export async function addMetaAccount(
	name: string | null,
	credential: MetaCredentialInput,
): Promise<MetaAccount> {
	try {
		return accountSchema.parse(await commands.addMetaAccount(name, credential));
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

export async function refreshMetaAccount(
	accountId: string,
	force: boolean | null = null,
): Promise<MetaAccount> {
	try {
		return accountSchema.parse(
			await commands.refreshMetaAccount(accountId, force),
		);
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

/** Merges a refresh result over the previous account, keeping its usage on partial failures. */
export function mergeMetaRefresh(
	previous: MetaAccount,
	next: MetaAccount,
): MetaAccount {
	return {
		...next,
		usage: next.usage ?? previous.usage,
		stale: next.stale,
	};
}

/** Marks an account stale with the refresh error attached, keeping its last usage. */
export function metaRefreshError(
	account: MetaAccount,
	fallback: string,
	error: unknown,
): MetaAccount {
	return {
		...account,
		stale: account.usage !== null,
		error: error instanceof Error && error.message ? error.message : fallback,
	};
}

/**
 * Refreshes every Meta account (canonical quota query function).
 * Per-account failures keep the last known usage marked stale instead of
 * discarding the whole batch (same merge as the single-account refresh).
 */
export async function refreshAllMetaAccounts(
	force: boolean | null = null,
): Promise<MetaAccount[]> {
	const current = await getMetaAccounts();
	return Promise.all(
		current.map(async (account) => {
			try {
				return mergeMetaRefresh(
					account,
					await refreshMetaAccount(account.id, force),
				);
			} catch (error) {
				return metaRefreshError(
					account,
					i18n.t("accounts.meta.errors.refresh"),
					error,
				);
			}
		}),
	);
}

export async function removeMetaAccount(accountId: string): Promise<void> {
	try {
		await commands.removeMetaAccount(accountId);
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

export async function startMetaLogin(): Promise<MetaLoginAttempt> {
	try {
		return loginAttemptSchema.parse(await commands.startMetaLogin());
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

export async function completeMetaLogin(
	attemptId: string,
): Promise<MetaLoginCompletion> {
	try {
		return loginCompletionSchema.parse(
			await commands.completeMetaLogin(attemptId),
		);
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

export async function cancelMetaLogin(attemptId: string): Promise<void> {
	try {
		await commands.cancelMetaLogin(attemptId);
	} catch (error) {
		throw normalizeIpcError(error);
	}
}
