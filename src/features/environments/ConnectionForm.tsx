import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import {
	type EnvironmentDraft,
	environments,
	type SshEnvironment,
	type SshInventory,
	validateEnvironment,
} from "@/lib/ipc/environments";
import { ManualConnectionFields } from "./ManualConnectionFields";
import { SshAliasField } from "./SshAliasField";

export function ConnectionForm({
	initial,
	onClose,
	onSaved,
	onChange,
}: {
	initial: SshEnvironment | null;
	onClose: () => void;
	onSaved: (item: SshEnvironment) => void;
	onChange: () => void;
}) {
	const { t } = useTranslation();
	const formId = useId();
	const returnFocus = useRef(
		document.activeElement instanceof HTMLElement
			? document.activeElement
			: null,
	);
	const [name, setName] = useState(initial?.name ?? "");
	const [mode, setMode] = useState<"alias" | "manual">(
		initial?.connection.mode ?? "alias",
	);
	const [alias, setAlias] = useState(
		initial?.connection.mode === "alias" ? initial.connection.alias : "",
	);
	const [host, setHost] = useState(
		initial?.connection.mode === "manual" ? initial.connection.host : "",
	);
	const [user, setUser] = useState(
		initial?.connection.mode === "manual" ? initial.connection.user : "",
	);
	const [port, setPort] = useState(
		initial?.connection.mode === "manual"
			? String(initial.connection.port)
			: "22",
	);
	const [error, setError] = useState("");
	const [result, setResult] = useState<SshInventory | null>(null);
	const [busy, setBusy] = useState(false);
	const token = useRef(0);
	useEffect(
		() => () => {
			token.current++;
		},
		[],
	);
	function changed() {
		token.current++;
		setResult(null);
		setError("");
		setBusy(false);
		onChange();
	}
	function value(): EnvironmentDraft {
		return {
			name,
			connection:
				mode === "alias"
					? { mode, alias }
					: { mode, host, user, port: Number(port) },
		};
	}
	function requestClose() {
		if (busy) return;
		onClose();
	}
	async function run(save: boolean) {
		if (busy) return;
		const draft = value();
		const invalid = validateEnvironment(draft);
		if (invalid) {
			setError(invalid);
			return;
		}
		const current = ++token.current;
		setBusy(true);
		setError("");
		try {
			if (save) {
				const item = await environments.save(initial?.id ?? null, draft);
				if (current === token.current) onSaved(item);
			} else {
				const found = await environments.test(draft);
				if (current === token.current) setResult(found);
			}
		} catch (err) {
			if (current === token.current) setError(environments.message(err));
		} finally {
			if (current === token.current) setBusy(false);
		}
	}
	const preventWhileBusy = (event: { preventDefault: () => void }) => {
		if (busy) event.preventDefault();
	};
	return (
		<Dialog
			open
			onOpenChange={(open) => {
				// While an IPC is in flight the backend may already persist; closing here must not discard that success (it would duplicate on re-save).
				if (!open && !busy) onClose();
			}}
		>
			<DialogContent
				className="max-h-dvh overflow-y-auto"
				onEscapeKeyDown={preventWhileBusy}
				onInteractOutside={preventWhileBusy}
				onCloseAutoFocus={(event) => {
					if (returnFocus.current?.isConnected) {
						event.preventDefault();
						returnFocus.current.focus();
					}
				}}
			>
				<DialogHeader>
					<DialogTitle>
						{initial
							? t("environments.editsshenvironment")
							: t("environments.addsshenvironment")}
					</DialogTitle>
					<DialogDescription>
						{t("environments.authenticationandhostkeyapproval")}
					</DialogDescription>
				</DialogHeader>
				<div className="space-y-4">
					<div className="space-y-1.5">
						<Label htmlFor={`${formId}-name`}>
							{t("environments.displayname")}
						</Label>
						<Input
							id={`${formId}-name`}
							disabled={busy}
							value={name}
							onChange={(event) => {
								changed();
								setName(event.target.value);
							}}
						/>
					</div>
					<div className="space-y-1.5">
						<Label htmlFor={`${formId}-mode`}>
							{t("environments.connectionmode")}
						</Label>
						<Select
							disabled={busy}
							value={mode}
							onValueChange={(next) => {
								changed();
								setMode(next as "alias" | "manual");
							}}
						>
							<SelectTrigger id={`${formId}-mode`} className="w-full">
								<SelectValue />
							</SelectTrigger>
							<SelectContent>
								<SelectItem value="alias">
									{t("environments.opensshalias")}
								</SelectItem>
								<SelectItem value="manual">
									{t("environments.hostuserandport")}
								</SelectItem>
							</SelectContent>
						</Select>
					</div>
					{mode === "alias" ? (
						<SshAliasField
							id={`${formId}-alias`}
							disabled={busy}
							value={alias}
							onChange={(next) => {
								changed();
								setAlias(next);
							}}
						/>
					) : (
						<ManualConnectionFields
							disabled={busy}
							formId={formId}
							host={host}
							user={user}
							port={port}
							onChanged={changed}
							onHostChange={setHost}
							onUserChange={setUser}
							onPortChange={setPort}
						/>
					)}
					{error && (
						<Alert variant="destructive">
							<AlertDescription>{error}</AlertDescription>
						</Alert>
					)}
					{result && (
						<p role="status">
							{t("environments.connectedto", {
								user: result.user,
								host: result.host,
								port: result.port,
							})}
						</p>
					)}
					<div className="flex flex-wrap gap-2">
						<Button
							variant="outline"
							disabled={busy}
							onClick={() => void run(false)}
						>
							{t("environments.testconnection")}
						</Button>
						<Button disabled={busy} onClick={() => void run(true)}>
							{t("environments.saveenvironment")}
						</Button>
						<Button variant="ghost" disabled={busy} onClick={requestClose}>
							{t("accounts.common.cancel")}
						</Button>
					</div>
				</div>
			</DialogContent>
		</Dialog>
	);
}
