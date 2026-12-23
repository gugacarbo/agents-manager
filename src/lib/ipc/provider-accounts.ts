import { listen } from "@tauri-apps/api/event";
import { z } from "zod";
import { isTauriRuntime } from "./agents";

const payloadSchema = z.object({
	provider: z.enum(["codex", "platon", "meta", "openrouter"]),
});

export type ProviderAccountsId = z.infer<typeof payloadSchema>["provider"];

/** Backend notification that a provider's saved accounts or readings changed. */
export async function listenProviderAccountsChanged(
	onChange: (provider: ProviderAccountsId) => void,
): Promise<() => void> {
	if (!isTauriRuntime()) return () => {};
	return listen("provider-accounts-changed", (event) => {
		const parsed = payloadSchema.safeParse(event.payload);
		if (parsed.success) onChange(parsed.data.provider);
	});
}
