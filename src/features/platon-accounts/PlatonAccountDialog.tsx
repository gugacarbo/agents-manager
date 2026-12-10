import { type FormEvent, useEffect, useState } from "react";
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
import type { PlatonCredentialInput } from "@/lib/ipc/platon-accounts";

export function PlatonAccountDialog({
	open,
	onOpenChange,
	onSubmit,
	isPending,
	errorMessage,
}: {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	onSubmit: (credential: PlatonCredentialInput) => Promise<boolean>;
	isPending: boolean;
	errorMessage: string | null;
}) {
	const [credentialKind, setCredentialKind] = useState<
		"environment" | "pasted"
	>("environment");
	const [variableName, setVariableName] = useState("PLATON_LLM_KEY");
	const [credential, setCredential] = useState("");
	useEffect(() => {
		if (!open) {
			setCredential("");
			setVariableName("PLATON_LLM_KEY");
			setCredentialKind("environment");
		}
	}, [open]);

	async function submit(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		const input: PlatonCredentialInput =
			credentialKind === "environment"
				? { kind: "environment", variableName: variableName.trim() }
				: { kind: "pasted", credential };
		if (await onSubmit(input)) {
			setCredential("");
			onOpenChange(false);
		}
	}

	return (
		<Dialog
			open={open}
			onOpenChange={(nextOpen) => !isPending && onOpenChange(nextOpen)}
		>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>Add Platon account</DialogTitle>
					<DialogDescription>
						Verify usage with an environment variable or a key stored in the
						system keyring.
					</DialogDescription>
				</DialogHeader>
				<form className="space-y-4" onSubmit={(event) => void submit(event)}>
					<RadioGroup
						value={credentialKind}
						onValueChange={(value) =>
							setCredentialKind(value as "environment" | "pasted")
						}
					>
						<div className="flex items-center gap-2">
							<RadioGroupItem value="environment" id="platon-credential-env" />
							<Label htmlFor="platon-credential-env">
								Use an environment variable
							</Label>
						</div>
						<div className="flex items-center gap-2">
							<RadioGroupItem value="pasted" id="platon-credential-pasted" />
							<Label htmlFor="platon-credential-pasted">Paste an API key</Label>
						</div>
					</RadioGroup>
					{credentialKind === "environment" ? (
						<div className="space-y-2">
							<Label htmlFor="platon-env-name">Environment variable</Label>
							<Input
								id="platon-env-name"
								value={variableName}
								autoComplete="off"
								required
								onChange={(event) => setVariableName(event.target.value)}
							/>
						</div>
					) : (
						<div className="space-y-2">
							<Label htmlFor="platon-api-key">API key</Label>
							<Input
								id="platon-api-key"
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
							<AlertTitle>Could not add Platon account</AlertTitle>
							<AlertDescription>{errorMessage}</AlertDescription>
						</Alert>
					)}
					<DialogFooter>
						<Button
							type="button"
							variant="outline"
							disabled={isPending}
							onClick={() => onOpenChange(false)}
						>
							Cancel
						</Button>
						<Button
							type="submit"
							disabled={
								isPending || (credentialKind === "pasted" && !credential.trim())
							}
						>
							{isPending && <Spinner aria-hidden="true" />}
							Add account
						</Button>
					</DialogFooter>
				</form>
			</DialogContent>
		</Dialog>
	);
}
