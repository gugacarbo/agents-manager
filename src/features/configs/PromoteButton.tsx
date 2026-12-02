import { useId, useMemo, useState } from "react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
	NativeSelect,
	NativeSelectOption,
} from "@/components/ui/native-select";
import type { ConfigDocument } from "@/lib/configs";
import { library } from "@/lib/library";
import { parseStructured } from "@/lib/structured";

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

	async function promote() {
		try {
			const mcpServerName =
				mcpServerNames.length > 0 && selectedServer !== ALL_MCP_SERVERS
					? selectedServer
					: undefined;
			await library.promote({
				path: document.entry.path,
				category: document.entry.category,
				name,
				confirmLiteralSecrets: confirmed,
				...(mcpServerName ? { mcpServerName } : {}),
			});
			setDone(true);
			setOpen(false);
			setError("");
		} catch (err) {
			if (err === "SecretConfirmationRequired") {
				setNeedsConfirmation(true);
				setConfirmed(false);
			} else setError(library.message(err));
		}
	}
	return (
		<div className="space-y-2">
			<Button variant="outline" onClick={() => setOpen(!open)}>
				Promote to library
			</Button>
			{done && <p role="status">Added to library.</p>}
			{open && (
				<div className="space-y-2 rounded-lg border border-border p-3">
					<p className="text-sm">The saved file on disk will be promoted.</p>
					{mcpServerNames.length > 0 && (
						<div className="space-y-1.5">
							<Label htmlFor={`${id}-mcp-server`}>MCP server to promote</Label>
							<NativeSelect
								id={`${id}-mcp-server`}
								wrapperClassName="w-full"
								value={selectedServer}
								onChange={(event) => handleServerChange(event.target.value)}
							>
								<NativeSelectOption value={ALL_MCP_SERVERS}>
									All servers
								</NativeSelectOption>
								{mcpServerNames.map((serverName) => (
									<NativeSelectOption key={serverName} value={serverName}>
										{serverName}
									</NativeSelectOption>
								))}
							</NativeSelect>
						</div>
					)}
					<div className="space-y-1.5">
						<Label htmlFor={`${id}-name`}>Library item name</Label>
						<Input
							id={`${id}-name`}
							value={name}
							onChange={(event) => {
								setCustomName(true);
								setName(event.target.value);
							}}
						/>
					</div>
					{needsConfirmation && (
						<div className="flex items-start gap-2">
							<Checkbox
								id={`${id}-confirm`}
								checked={confirmed}
								onCheckedChange={(checked) => setConfirmed(checked === true)}
							/>
							<Label htmlFor={`${id}-confirm`} className="font-normal">
								This file contains literal secrets. Consider using {`\${VAR};`}{" "}
								I confirm storing them in the library.
							</Label>
						</div>
					)}
					{error && (
						<Alert variant="destructive">
							<AlertDescription>{error}</AlertDescription>
						</Alert>
					)}
					<Button
						disabled={!name.trim() || (needsConfirmation && !confirmed)}
						onClick={() => void promote()}
					>
						Confirm promotion
					</Button>
				</div>
			)}
		</div>
	);
}
