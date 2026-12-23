import { z } from "zod";
import {
	commands,
	type PlatonAccount_Serialize,
	type PlatonBudgetWindow_Serialize,
	type PlatonPaygBalance_Serialize,
	type PlatonPoolEntry_Serialize,
	type PlatonPools_Serialize,
	type PlatonRateLimitSnapshot_Serialize,
	type PlatonRateLimitValues_Serialize,
	type PlatonUsageSnapshot_Serialize,
} from "@/bindings/tauri";
import { i18n } from "@/lib/i18n";
import { formatCoreError } from "@/lib/ipc/ipc-errors";
import { quotaIconPlanSchema } from "@/lib/ipc/quota-icon-plan";

const poolEntrySchema = z.object({
	duration: z.string().nullable(),
	maxBudget: z.number().nullable(),
	spent: z.number().nullable(),
	pct: z.number().nullable(),
	resetAt: z.string().nullable(),
	esgotado: z.boolean().nullable(),
}) satisfies z.ZodType<PlatonPoolEntry_Serialize>;

const poolsSchema = z.object({
	// The backend echoes the server-provided mode string verbatim;
	// accept any value instead of failing the whole account list.
	modo: z.string(),
	auto: poolEntrySchema.array(),
	nomeados: poolEntrySchema.array(),
}) satisfies z.ZodType<PlatonPools_Serialize>;

const paygSchema = z.object({
	maxBudget: z.number().nullable(),
	spent: z.number().nullable(),
	restante: z.number().nullable(),
	esgotado: z.boolean().nullable(),
}) satisfies z.ZodType<PlatonPaygBalance_Serialize>;

const usageSchema = z.object({
	fetchedAt: z.string(),
	keyAlias: z.string().nullable(),
	blocked: z.boolean().nullable(),
	totalSpend: z.number().nullable(),
	creditsPerUsd: z.number().nullable(),
	currency: z.string().nullable(),
	regime: z.string().nullable(),
	windows: z.array(
		z.object({
			duration: z.string().nullable(),
			maxBudget: z.number().nullable(),
			spent: z.number().nullable(),
			pct: z.number().nullable(),
			resetAt: z.string().nullable(),
		}) satisfies z.ZodType<PlatonBudgetWindow_Serialize>,
	),
	pools: poolsSchema.nullable(),
	payg: paygSchema.nullable(),
}) satisfies z.ZodType<PlatonUsageSnapshot_Serialize>;

const rateLimitsSchema = z.object({
	sampledAt: z.string(),
	modelsAvailable: z.boolean(),
	publicFreeModelsAvailable: z.boolean(),
	inferenceAttempted: z.boolean(),
	inferenceSucceeded: z.boolean(),
	limits: z.object({
		requestsLimit: z.number().nullable(),
		requestsRemaining: z.number().nullable(),
		tokensLimit: z.number().nullable(),
		tokensRemaining: z.number().nullable(),
		maxParallelRequestsLimit: z.number().nullable(),
		maxParallelRequestsRemaining: z.number().nullable(),
	}) satisfies z.ZodType<PlatonRateLimitValues_Serialize>,
}) satisfies z.ZodType<PlatonRateLimitSnapshot_Serialize>;

const accountSchema = z.object({
	id: z.string(),
	name: z.string(),
	status: z.enum(["ready", "unavailable"]),
	credentialSource: z.enum(["environment", "secretService"]),
	keyAlias: z.string().nullable(),
	usage: usageSchema.nullable(),
	rateLimits: rateLimitsSchema.nullable(),
	quotaIcon: quotaIconPlanSchema,
	stale: z.boolean(),
	error: z.string().nullable(),
}) satisfies z.ZodType<PlatonAccount_Serialize>;

export type PlatonPoolEntry = z.infer<typeof poolEntrySchema>;
export type PlatonRateLimits = z.infer<typeof rateLimitsSchema>;
export type PlatonAccount = z.infer<typeof accountSchema>;
export type PlatonCredentialInput =
	| { kind: "environment"; variableName: string }
	| { kind: "pasted"; credential: string };

/** Canonical query key for the Platon accounts + usage query. */
export const platonAccountsQueryKey = ["platon-accounts"] as const;

function normalizeIpcError(error: unknown): Error {
	return formatCoreError(error);
}

async function getPlatonAccounts(): Promise<PlatonAccount[]> {
	try {
		return z.array(accountSchema).parse(await commands.getPlatonAccounts());
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

export async function addPlatonAccount(
	name: string | null,
	credential: PlatonCredentialInput,
): Promise<PlatonAccount> {
	try {
		return accountSchema.parse(
			await commands.addPlatonAccount(name, credential),
		);
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

export async function refreshPlatonAccount(
	accountId: string,
	force: boolean | null = null,
): Promise<PlatonAccount> {
	try {
		return accountSchema.parse(
			await commands.refreshPlatonAccount(accountId, force),
		);
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

/** Merges a refresh result over the previous account, keeping its usage on partial failures. */
export function mergePlatonRefresh(
	previous: PlatonAccount,
	next: PlatonAccount,
): PlatonAccount {
	return {
		...next,
		usage: next.usage ?? previous.usage,
		stale: next.stale,
	};
}

/** Marks an account stale with the refresh error attached, keeping its last usage. */
export function platonRefreshError(
	account: PlatonAccount,
	fallback: string,
	error: unknown,
): PlatonAccount {
	return {
		...account,
		stale: account.usage !== null,
		error: error instanceof Error && error.message ? error.message : fallback,
	};
}

/**
 * Refreshes every Platon account (canonical quota query function).
 * Per-account failures keep the last known usage marked stale instead of
 * discarding the whole batch (same merge as the single-account refresh).
 */
export async function refreshAllPlatonAccounts(
	force: boolean | null = null,
): Promise<PlatonAccount[]> {
	const current = await getPlatonAccounts();
	return Promise.all(
		current.map(async (account) => {
			try {
				return mergePlatonRefresh(
					account,
					await refreshPlatonAccount(account.id, force),
				);
			} catch (error) {
				return platonRefreshError(
					account,
					i18n.t("accounts.platon.errors.refresh"),
					error,
				);
			}
		}),
	);
}

export async function testPlatonRateLimits(
	accountId: string,
): Promise<PlatonRateLimits> {
	try {
		return rateLimitsSchema.parse(
			await commands.testPlatonRateLimits(accountId),
		);
	} catch (error) {
		throw normalizeIpcError(error);
	}
}

export async function removePlatonAccount(accountId: string): Promise<void> {
	try {
		await commands.removePlatonAccount(accountId);
	} catch (error) {
		throw normalizeIpcError(error);
	}
}
