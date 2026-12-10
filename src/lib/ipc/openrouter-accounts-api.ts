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

export async function removeOpenRouterAccount(id: string) {
	await call(() => commands.removeOpenrouterAccount(id));
}
