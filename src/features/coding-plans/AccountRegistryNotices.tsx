import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
	accountRegistryNoticesQueryKey,
	dismissAccountRegistryNotice,
	getAccountRegistryNotices,
} from "@/lib/ipc/account-notices";

const providerNames = {
	codex: "Codex",
	platon: "Platon",
	meta: "Meta",
	openrouter: "OpenRouter",
} as const;

/** Says which saved account lists were damaged and where the file was kept. */
export function AccountRegistryNotices() {
	const { t } = useTranslation();
	const queryClient = useQueryClient();
	const { data } = useQuery({
		queryKey: accountRegistryNoticesQueryKey,
		queryFn: getAccountRegistryNotices,
	});
	const dismiss = useMutation({
		mutationFn: dismissAccountRegistryNotice,
		onError: () => toast.error(t("codingPlans.dismissnoticefailed")),
		onSettled: () =>
			queryClient.invalidateQueries({
				queryKey: accountRegistryNoticesQueryKey,
			}),
	});
	return data?.map((notice) => (
		<Alert key={`${notice.provider}:${notice.fileName}`} variant="destructive">
			<AlertTitle>
				{t("codingPlans.registrydamaged", {
					provider: providerNames[notice.provider],
				})}
			</AlertTitle>
			<AlertDescription className="w-full space-y-2">
				<p className="break-all">
					{t("codingPlans.registrydamageddescription", { path: notice.path })}
				</p>
				<Button
					size="sm"
					variant="outline"
					disabled={dismiss.isPending}
					onClick={() => dismiss.mutate(notice)}
				>
					{t("codingPlans.dismissnotice")}
				</Button>
			</AlertDescription>
		</Alert>
	));
}
