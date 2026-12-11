import { z } from "zod";
import { commands } from "@/bindings/tauri";
import { formatCoreError } from "@/lib/ipc/ipc-errors";
import { quotaIconPlanSchema } from "@/lib/ipc/quota-icon-plan";

const poolEntrySchema = z.object({
	duration: z.string().nullable(),
	maxBudget: z.number().nullable(),
	spent: z.number().nullable(),
	pct: z.number().nullable(),
	resetAt: z.string().nullable(),
	esgotado: z.boolean().nullable(),
});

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
		}),
	),
	pools: z
		.object({
			modo: z.literal("pools"),
			auto: poolEntrySchema.array(),
			nomeados: poolEntrySchema.array(),
		})
		.nullable(),
	payg: z
		.object({
			maxBudget: z.number().nullable(),
			spent: z.number().nullable(),
			restante: z.number().nullable(),
			esgotado: z.boolean().nullable(),
		})
		.nullable(),
});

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
	}),
});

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
});

export type PlatonPoolEntry = z.infer<typeof poolEntrySchema>;
export type PlatonRateLimits = z.infer<typeof rateLimitsSchema>;
export type PlatonAccount = z.infer<typeof accountSchema>;
export type PlatonCredentialInput =
	| { kind: "environment"; variableName: string }
	| { kind: "pasted"; credential: string };

function normalizeIpcError(error: unknown): Error {
	return formatCoreError(error);
}

export async function getPlatonAccounts(): Promise<PlatonAccount[]> {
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
): Promise<PlatonAccount> {
	try {
		return accountSchema.parse(await commands.refreshPlatonAccount(accountId));
	} catch (error) {
		throw normalizeIpcError(error);
	}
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
