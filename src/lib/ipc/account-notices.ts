import { z } from "zod";
import { type AccountRegistryNotice, commands } from "@/bindings/tauri";
import { isTauriRuntime } from "./agents";
import { formatCoreError } from "./ipc-errors";

const noticeSchema = z.object({
	provider: z.enum(["codex", "platon", "meta", "openrouter"]),
	fileName: z.string(),
	path: z.string(),
}) satisfies z.ZodType<AccountRegistryNotice>;

export type { AccountRegistryNotice };

export const accountRegistryNoticesQueryKey = [
	"account-registry-notices",
] as const;

/** Damaged account files that were set aside and not yet dismissed. */
export async function getAccountRegistryNotices(): Promise<
	AccountRegistryNotice[]
> {
	if (!isTauriRuntime()) return [];
	try {
		return z
			.array(noticeSchema)
			.parse(await commands.getAccountRegistryNotices());
	} catch (error) {
		throw formatCoreError(error);
	}
}

export async function dismissAccountRegistryNotice({
	provider,
	fileName,
}: AccountRegistryNotice): Promise<void> {
	try {
		await commands.dismissAccountRegistryNotice(provider, fileName);
	} catch (error) {
		throw formatCoreError(error);
	}
}
