import { z } from "zod";
import { commands } from "@/bindings/tauri";
import { formatCoreError } from "./ipc-errors";

const usageSchema = z.object({
	dailyUsd: z.number(),
	weeklyUsd: z.number(),
	monthlyUsd: z.number(),
	limitUsd: z.number().nullable(),
	remainingUsd: z.number().nullable(),
	limitReset: z.string().nullable(),
	expiresAt: z.string().nullable(),
});
const accountSchema = z.object({
	id: z.string(),
	name: z.string(),
	source: z.enum(["api_key", "oauth"]),
	usage: usageSchema.nullable(),
	lastCheckedAt: z.string().nullable(),
	error: z.string().nullable(),
});
export type OpenRouterAccount = z.infer<typeof accountSchema>;

/** Canonical query key for the OpenRouter accounts + usage query. */
export const openRouterAccountsQueryKey = ["openrouter-accounts"] as const;

async function call<T>(run: () => Promise<T>): Promise<T> {
	try {
		return await run();
	} catch (error) {
		throw formatCoreError(error);
	}
}

export async function getOpenRouterAccounts() {
	return call(async () =>
		z.array(accountSchema).parse(await commands.getOpenrouterAccounts()),
	);
}

export async function addOpenRouterAccount(name: string, key: string) {
	return call(async () =>
		accountSchema.parse(await commands.addOpenrouterAccount(name, key)),
	);
}

export async function connectOpenRouterAccount(name: string) {
	return call(async () =>
		accountSchema.parse(await commands.connectOpenrouterAccount(name)),
	);
}

export async function cancelOpenRouterConnection() {
	await call(() => commands.cancelOpenrouterConnection());
}

export async function refreshOpenRouterAccount(id: string) {
	return call(async () =>
		accountSchema.parse(await commands.refreshOpenrouterAccount(id)),
	);
}

/**
 * Refreshes every OpenRouter account (canonical quota query function).
 * Per-account failures keep the account with its error attached instead of
 * discarding the whole batch (same behavior as the manual refresh).
 */
export async function refreshAllOpenRouterAccounts() {
	const current = await getOpenRouterAccounts();
	const accounts: OpenRouterAccount[] = [];
	for (const account of current) {
		try {
			accounts.push(await refreshOpenRouterAccount(account.id));
		} catch (error) {
			accounts.push({
				...account,
				error:
					error instanceof Error ? error.message : "Could not refresh usage.",
			});
		}
	}
	return accounts;
}

export async function removeOpenRouterAccount(id: string) {
	await call(() => commands.removeOpenrouterAccount(id));
}
