import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { isTauriRuntime } from "@/lib/ipc/agents";
import { aiKeyConfigured, saveAiKey } from "@/lib/ipc/ai-models";

const keyStatus = ["ai-key-configured"] as const;
export function useAiKeyStatus() {
	return useQuery({
		queryKey: keyStatus,
		queryFn: () => aiKeyConfigured(),
		enabled: isTauriRuntime(),
		staleTime: Number.POSITIVE_INFINITY,
	});
}
export function useSaveAiKey() {
	const client = useQueryClient();
	const [isPending, setPending] = useState(false);
	const [isError, setError] = useState(false);
	async function save(key: string) {
		setPending(true);
		setError(false);
		try {
			await saveAiKey(key);
			client.setQueryData(keyStatus, true);
		} catch {
			setError(true);
		} finally {
			setPending(false);
		}
	}
	return { save, isPending, isError };
}
export function openAiKeySettings() {
	window.dispatchEvent(new Event("open-ai-key-settings"));
}
