import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { i18n } from "@/lib/i18n";
import {
	addOpenRouterAccount,
	cancelOpenRouterConnection,
	connectOpenRouterAccount,
	type OpenRouterAccount,
	openRouterAccountsQueryKey,
} from "@/lib/ipc/openrouter-accounts-api";

export function OpenRouterAddDialog({
	open,
	onOpenChange,
	onAdded,
}: {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	onAdded: (account: OpenRouterAccount) => void;
}) {
	const { t } = useTranslation();
	const queryClient = useQueryClient();
	const [name, setName] = useState("");
	const [manual, setManual] = useState(false);
	const [pending, setPending] = useState<"manual" | "oauth" | null>(null);
	const [error, setError] = useState<string | null>(null);
	const pendingRef = useRef<"manual" | "oauth" | null>(null);
	const cancelingRef = useRef(false);

	function close() {
		setName("");
		setManual(false);
		setError(null);
		onOpenChange(false);
	}

	const onMutationSuccess = (account: OpenRouterAccount) => {
		onAdded(account);
		toast.success(i18n.t("accounts.openrouter.openrouteraccountadded"));
		close();
	};

	const onMutationError = (cause: unknown) => {
		setError(
			cause instanceof Error
				? cause.message
				: t("accounts.openrouter.errors.add"),
		);
	};

	const connectMutation = useMutation({
		mutationFn: (label: string) => connectOpenRouterAccount(label),
		onMutate: async () => {
			setError(null);
			await queryClient.cancelQueries({ queryKey: openRouterAccountsQueryKey });
		},
		onSuccess: onMutationSuccess,
		onError: onMutationError,
		onSettled: () => {
			pendingRef.current = null;
			setPending(null);
		},
	});

	const addKeyMutation = useMutation({
		// The key is in the mutation variables: do not keep them cached.
		gcTime: 0,
		mutationFn: ({ label, key }: { label: string; key: string }) =>
			addOpenRouterAccount(label, key),
		onMutate: async () => {
			setError(null);
			await queryClient.cancelQueries({ queryKey: openRouterAccountsQueryKey });
		},
		onSuccess: onMutationSuccess,
		onError: onMutationError,
		onSettled: () => {
			pendingRef.current = null;
			setPending(null);
		},
	});

	const cancelMutation = useMutation({
		mutationFn: () => cancelOpenRouterConnection(),
		onError: () => {
			pendingRef.current = null;
			setPending(null);
			setError(t("accounts.openrouter.errors.cancel"));
		},
		onSettled: () => {
			cancelingRef.current = false;
		},
	});

	const canceling = cancelMutation.isPending;

	function add(key?: string) {
		if (pendingRef.current || cancelingRef.current) return;
		const label = name.trim() || "OpenRouter";
		if (key === undefined) {
			pendingRef.current = "oauth";
			setPending("oauth");
			connectMutation.mutate(label);
		} else {
			pendingRef.current = "manual";
			setPending("manual");
			addKeyMutation.mutate(
				{ label, key },
				{ onSettled: () => addKeyMutation.reset() },
			);
		}
	}

	function cancel() {
		if (cancelingRef.current || pendingRef.current !== "oauth") return;
		cancelingRef.current = true;
		cancelMutation.mutate();
	}

	return (
		<Dialog
			open={open}
			onOpenChange={(next) => {
				if (!next && !pending) close();
			}}
		>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>
						{t("accounts.openrouter.addopenrouteraccount")}
					</DialogTitle>
					<DialogDescription>
						{t("accounts.openrouter.connectingwithopenroutercreatesa")}
					</DialogDescription>
				</DialogHeader>
				<form
					className="grid gap-4"
					onSubmit={(event) => {
						event.preventDefault();
						if (pendingRef.current || pending || !manual) return;
						const key = new FormData(event.currentTarget).get("apiKey");
						event.currentTarget.reset();
						if (typeof key === "string" && key.trim()) void add(key.trim());
					}}
				>
					<div className="grid gap-2">
						<Label htmlFor="openrouter-name">
							{t("accounts.openrouter.nameoptional")}
						</Label>
						<Input
							id="openrouter-name"
							maxLength={80}
							value={name}
							onChange={(event) => setName(event.target.value)}
							disabled={pending !== null}
						/>
					</div>
					{manual ? (
						<div className="grid gap-2">
							<Label htmlFor="openrouter-api-key">
								{t("accounts.openrouter.apikey")}
							</Label>
							<Input
								id="openrouter-api-key"
								name="apiKey"
								type="password"
								autoComplete="off"
								disabled={pending !== null}
								required
							/>
						</div>
					) : null}
					{pending === "oauth" ? (
						<p role="status">
							{t("accounts.openrouter.finishauthorizationinyourbrowser")}
						</p>
					) : null}
					{error ? (
						<p role="alert" className="text-sm text-destructive">
							{error}
						</p>
					) : null}
					<DialogFooter>
						{pending === "oauth" ? (
							<Button
								type="button"
								variant="outline"
								disabled={canceling}
								onClick={() => void cancel()}
							>
								{t("accounts.openrouter.cancelauthorization")}
							</Button>
						) : null}
						{manual ? (
							<Button type="submit" disabled={pending !== null}>
								{t("accounts.openrouter.addapikey")}
							</Button>
						) : (
							<>
								<Button
									type="button"
									variant="outline"
									disabled={pending !== null}
									onClick={() => setManual(true)}
								>
									{t("accounts.openrouter.addapikey")}
								</Button>
								<Button
									type="button"
									disabled={pending !== null || canceling}
									onClick={() => void add()}
								>
									{t("accounts.openrouter.connectwithopenrouter")}
								</Button>
							</>
						)}
					</DialogFooter>
				</form>
			</DialogContent>
		</Dialog>
	);
}
