import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useId, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
	Collapsible,
	CollapsibleContent,
	CollapsibleTrigger,
} from "@/components/ui/collapsible";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import type { ConfigDocument } from "@/lib/ipc/configs";
import { errorCode } from "@/lib/ipc/ipc-errors";
import { library, libraryItemsQueryKey } from "@/lib/ipc/library";
import { parseStructured } from "@/lib/utils/structured";

const ALL_MCP_SERVERS = "__all__";

function extractMcpServerNames(document: ConfigDocument): string[] {
	if (
		document.entry.category !== "mcps" ||
		(document.entry.format !== "json" && document.entry.format !== "toml")
	) {
		return [];
	}
	try {
		return parseStructured(document.content, document.entry.format).servers.map(
			(server) => server.name,
		);
	} catch {
		return [];
	}
}

export function PromoteButton({ document }: { document: ConfigDocument }) {
	const { t } = useTranslation();
	const queryClient = useQueryClient();
	const id = useId();
	const mcpServerNames = useMemo(
		() => extractMcpServerNames(document),
		[document],
	);
	const [open, setOpen] = useState(false);
	const [selectedServer, setSelectedServer] = useState(ALL_MCP_SERVERS);
	const [name, setName] = useState(document.entry.label);
	const [customName, setCustomName] = useState(false);
	const [confirmed, setConfirmed] = useState(false);
	const [needsConfirmation, setNeedsConfirmation] = useState(
		document.secretSpans.length > 0,
	);
	const [error, setError] = useState("");
	const [done, setDone] = useState(false);

	function handleServerChange(nextServer: string) {
		setSelectedServer(nextServer);
		if (!customName) {
			setName(
				nextServer === ALL_MCP_SERVERS ? document.entry.label : nextServer,
			);
		}
	}

	const promoteMutation = useMutation({
		mutationFn: (payload: Parameters<typeof library.promote>[0]) =>
			library.promote(payload),
		onMutate: () => {
			setError("");
		},
		onSuccess: () => {
			setDone(true);
			setOpen(false);
			setError("");
		},
		onError: (err) => {
			if (errorCode(err) === "SecretConfirmationRequired") {
				setNeedsConfirmation(true);
				setConfirmed(false);
				setError("");
			} else setError(library.message(err));
		},
		onSettled: () => {
			void queryClient.invalidateQueries({ queryKey: libraryItemsQueryKey });
		},
	});

	function promote() {
		setError("");
		const mcpServerName =
			mcpServerNames.length > 0 && selectedServer !== ALL_MCP_SERVERS
				? selectedServer
				: undefined;
		promoteMutation.mutate({
			path: document.entry.path,
			category: document.entry.category,
			name,
			confirmLiteralSecrets: confirmed,
			...(mcpServerName ? { mcpServerName } : {}),
		});
	}
	return (
		<Collapsible open={open} onOpenChange={setOpen} className="space-y-2">
			<CollapsibleTrigger asChild>
				<Button variant="outline">{t("configs.promotetolibrary")}</Button>
			</CollapsibleTrigger>
			{done && <p role="status">{t("configs.addedtolibrary")}</p>}
			<CollapsibleContent className="space-y-2 rounded-lg border border-border p-3">
				<p className="text-sm">{t("configs.thesavedfileondisk")}</p>
				{mcpServerNames.length > 0 && (
					<Field className="gap-1.5">
						<FieldLabel htmlFor={`${id}-mcp-server`}>
							{t("configs.mcpservertopromote")}
						</FieldLabel>
						<Select value={selectedServer} onValueChange={handleServerChange}>
							<SelectTrigger id={`${id}-mcp-server`} className="w-full">
								<SelectValue />
							</SelectTrigger>
							<SelectContent>
								<SelectItem value={ALL_MCP_SERVERS}>
									{t("configs.allservers")}
								</SelectItem>
								{mcpServerNames.map((serverName) => (
									<SelectItem key={serverName} value={serverName}>
										{serverName}
									</SelectItem>
								))}
							</SelectContent>
						</Select>
					</Field>
				)}
				<Field className="gap-1.5">
					<FieldLabel htmlFor={`${id}-name`}>
						{t("configs.libraryitemname")}
					</FieldLabel>
					<Input
						id={`${id}-name`}
						value={name}
						onChange={(event) => {
							setCustomName(true);
							setName(event.target.value);
						}}
					/>
				</Field>
				{needsConfirmation && (
					<Field orientation="horizontal" className="items-start gap-2">
						<Checkbox
							id={`${id}-confirm`}
							checked={confirmed}
							onCheckedChange={(checked) => setConfirmed(checked === true)}
						/>
						<FieldLabel htmlFor={`${id}-confirm`} className="font-normal">
							{t("configs.literalsecretsconfirmpromote", {
								example: `${"$"}VAR;`,
							})}
						</FieldLabel>
					</Field>
				)}
				{error && (
					<Alert variant="destructive">
						<AlertDescription>{error}</AlertDescription>
					</Alert>
				)}
				<Button
					disabled={
						!name.trim() ||
						(needsConfirmation && !confirmed) ||
						promoteMutation.isPending
					}
					onClick={promote}
				>
					{t("configs.confirmpromotion")}
				</Button>
			</CollapsibleContent>
		</Collapsible>
	);
}
