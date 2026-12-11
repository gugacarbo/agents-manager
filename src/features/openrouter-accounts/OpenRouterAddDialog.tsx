import { useState } from "react";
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
	const [name, setName] = useState("");
	const [manual, setManual] = useState(false);
	const [pending, setPending] = useState<"manual" | "oauth" | null>(null);
	const [canceling, setCanceling] = useState(false);
	const [error, setError] = useState<string | null>(null);

	function close() {
		setName("");
		setManual(false);
		setError(null);
		onOpenChange(false);
	}

	async function add(key?: string) {
		setPending(key === undefined ? "oauth" : "manual");
		setError(null);
		try {
			const label = name.trim() || "OpenRouter";
			const account =
				key === undefined
					? await connectOpenRouterAccount(label)
					: await addOpenRouterAccount(label, key);
			onAdded(account);
			toast.success(i18n.t("accounts.openrouter.openrouteraccountadded"));
			close();
		} catch (cause) {
			setError(
				cause instanceof Error
					? cause.message
					: "Could not add the OpenRouter account.",
			);
		} finally {
			setPending(null);
		}
	}

	async function cancel() {
		setCanceling(true);
		try {
			await cancelOpenRouterConnection();
		} catch {
			setError("Could not cancel OpenRouter authorization.");
		} finally {
			setCanceling(false);
		}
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
						if (pending || !manual) return;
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
