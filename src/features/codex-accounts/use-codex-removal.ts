import { useMutation } from "@tanstack/react-query";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { removeFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { accountRemovalKey } from "@/lib/hooks/provider-account-queries";
import { removeCodexAccount } from "@/lib/ipc/codex-accounts";

/**
 * Removes a Codex account. Not optimistic: the card and its favorite stay until
 * the backend confirms the removal.
 */
export function useCodexRemoval({
	acquireBusy,
	beginRemoval,
	onRemoved,
	onFailed,
	onSettled,
}: {
	acquireBusy: () => boolean;
	beginRemoval: (accountId: string) => Promise<void>;
	onRemoved: (accountId: string) => void;
	onFailed: (error: unknown) => void;
	onSettled: () => void;
}) {
	const { t } = useTranslation();
	const { mutate } = useMutation({
		mutationKey: accountRemovalKey("codex"),
		mutationFn: (id: string) => removeCodexAccount(id),
		onMutate: beginRemoval,
		onSuccess: (_data, id) => {
			onRemoved(id);
			removeFavoriteAccounts([`codex:${id}`]);
			toast.success(t("accounts.codex.toasts.removed"));
		},
		onError: onFailed,
		onSettled,
	});

	return useCallback(
		(accountId: string) => {
			if (acquireBusy()) mutate(accountId);
		},
		[acquireBusy, mutate],
	);
}
