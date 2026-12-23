import { type FormEvent, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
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
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Spinner } from "@/components/ui/spinner";
import type {
	MetaCredentialInput,
	MetaLoginAttempt,
} from "@/lib/ipc/meta-accounts";

export function MetaAccountDialog({
	open,
	onOpenChange,
	onSubmit,
	isPending,
	errorMessage,
	activeAttempt,
	isLoginPending,
	onBeginLogin,
	onPollLogin,
	onCancelLogin,
}: {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	onSubmit: (credential: MetaCredentialInput) => Promise<boolean>;
	isPending: boolean;
	errorMessage: string | null;
	activeAttempt: MetaLoginAttempt | null;
	isLoginPending: boolean;
	onBeginLogin: () => Promise<MetaLoginAttempt | null>;
	onPollLogin: () => Promise<void>;
	onCancelLogin: () => Promise<void>;
}) {
	const { t } = useTranslation();
	const [credentialKind, setCredentialKind] = useState<
		"oauth" | "environment" | "pasted"
	>("oauth");
	const [variableName, setVariableName] = useState("META_API_KEY");
	const [credential, setCredential] = useState("");

	useEffect(() => {
		if (!open) {
			setCredential("");
			setVariableName("META_API_KEY");
			setCredentialKind("oauth");
		}
	}, [open]);

	useEffect(() => {
		if (!open || !activeAttempt) return;
		const timer = window.setInterval(() => {
			void onPollLogin();
		}, 5000);
		return () => window.clearInterval(timer);
	}, [open, activeAttempt, onPollLogin]);

	async function submit(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		if (credentialKind === "oauth") return;
		const input: MetaCredentialInput =
			credentialKind === "environment"
				? { kind: "environment", variableName: variableName.trim() }
				: { kind: "pasted", credential };
		if (await onSubmit(input)) {
			setCredential("");
			onOpenChange(false);
		}
	}

	const close = () => {
		if (activeAttempt) {
			void onCancelLogin();
		}
		onOpenChange(false);
	};

	return (
		<Dialog
			open={open}
			onOpenChange={(nextOpen) => {
				if (!nextOpen) close();
				else onOpenChange(nextOpen);
			}}
		>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>{t("accounts.meta.addmetaaccount")}</DialogTitle>
					<DialogDescription>
						{t("accounts.meta.signinwithamuse")}
					</DialogDescription>
				</DialogHeader>
				<form className="space-y-4" onSubmit={(event) => void submit(event)}>
					<RadioGroup
						value={credentialKind}
						onValueChange={(value) =>
							setCredentialKind(value as "oauth" | "environment" | "pasted")
						}
					>
						<div className="flex items-center gap-2">
							<RadioGroupItem value="oauth" id="meta-credential-oauth" />
							<Label htmlFor="meta-credential-oauth">
								{t("accounts.meta.signinwithmetasubscription")}
							</Label>
						</div>
						{credentialKind === "oauth" && (
							<p className="text-xs text-muted-foreground">
								{t("accounts.meta.unofficialquota")}
							</p>
						)}
						<div className="flex items-center gap-2">
							<RadioGroupItem value="environment" id="meta-credential-env" />
							<Label htmlFor="meta-credential-env">
								{t("accounts.meta.useanenvironmentvariable")}
							</Label>
						</div>
						<div className="flex items-center gap-2">
							<RadioGroupItem value="pasted" id="meta-credential-pasted" />
							<Label htmlFor="meta-credential-pasted">
								{t("accounts.meta.pasteanapikey")}
							</Label>
						</div>
					</RadioGroup>

					{credentialKind === "oauth" && (
						<div className="space-y-3">
							{activeAttempt ? (
								<>
									<p className="text-sm text-muted-foreground">
										{t("accounts.meta.approvesignin")}{" "}
										<span className="font-mono font-semibold text-foreground">
											{activeAttempt.userCode}
										</span>
									</p>
									<p className="text-sm">
										<a
											className="break-all underline underline-offset-2"
											href={activeAttempt.verificationUrl}
											target="_blank"
											rel="noreferrer"
										>
											{activeAttempt.verificationUrl}
										</a>
									</p>
									<Button
										type="button"
										variant="secondary"
										disabled={isLoginPending}
										onClick={() => void onPollLogin()}
									>
										{isLoginPending && <Spinner aria-hidden="true" />}
										{t("accounts.meta.iapprovedchecksignin")}
									</Button>
								</>
							) : (
								<Button
									type="button"
									disabled={isLoginPending}
									onClick={() => void onBeginLogin()}
								>
									{isLoginPending && <Spinner aria-hidden="true" />}
									{t("accounts.meta.signinwithmeta")}
								</Button>
							)}
						</div>
					)}

					{credentialKind === "environment" && (
						<div className="space-y-2">
							<Label htmlFor="meta-env-name">
								{t("accounts.meta.environmentvariable")}
							</Label>
							<Input
								id="meta-env-name"
								value={variableName}
								autoComplete="off"
								required
								onChange={(event) => setVariableName(event.target.value)}
							/>
						</div>
					)}

					{credentialKind === "pasted" && (
						<div className="space-y-2">
							<Label htmlFor="meta-api-key">{t("accounts.meta.apikey")}</Label>
							<Input
								id="meta-api-key"
								type="password"
								value={credential}
								autoComplete="new-password"
								required
								onChange={(event) => setCredential(event.target.value)}
							/>
						</div>
					)}

					{errorMessage && (
						<Alert variant="destructive">
							<AlertTitle>
								{t("accounts.meta.couldnotaddmetaaccount")}
							</AlertTitle>
							<AlertDescription>{errorMessage}</AlertDescription>
						</Alert>
					)}

					<DialogFooter>
						<Button
							type="button"
							variant="outline"
							disabled={isPending}
							onClick={close}
						>
							{t("accounts.common.cancel")}
						</Button>
						{credentialKind !== "oauth" && (
							<Button
								type="submit"
								disabled={
									isPending ||
									(credentialKind === "pasted" && !credential.trim())
								}
							>
								{isPending && <Spinner aria-hidden="true" />}
								{t("accounts.common.addAccount")}
							</Button>
						)}
					</DialogFooter>
				</form>
			</DialogContent>
		</Dialog>
	);
}
