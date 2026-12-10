import { useEffect, useId, useState } from "react";
import { toast } from "sonner";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { Toggle } from "@/components/ui/toggle";
import { CodeEditor } from "@/components/widgets/CodeEditor";
import {
	type AgentKind,
	type Category,
	type LibraryItem,
	type LibrarySourceConfig,
	library,
} from "@/lib/ipc/library";
import type { SecretSpan } from "@/lib/utils/editor-secrets";

interface LibraryEditorProps {
	item: LibraryItem | null;
	sourceConfig?: LibrarySourceConfig | null;
	onClose: () => void;
	onSaved: () => Promise<void>;
}

export function LibraryEditor({
	item,
	sourceConfig,
	onClose,
	onSaved,
}: LibraryEditorProps) {
	const id = useId();
	const [name, setName] = useState(item?.name ?? "");
	const [category, setCategory] = useState<Category>(item?.category ?? "mcps");
	const [agent, setAgent] = useState<AgentKind | "">(item?.agent ?? "");
	const [content, setContent] = useState("");
	const [spans, setSpans] = useState<SecretSpan[]>([]);
	const [reveal, setReveal] = useState(false);
	const [confirmed, setConfirmed] = useState(false);
	const [needsConfirmation, setNeedsConfirmation] = useState(false);
	const [error, setError] = useState("");

	useEffect(() => {
		if (item) {
			library
				.read(item.id)
				.then((document) => {
					setContent(document.content);
					setSpans(document.secretSpans);
				})
				.catch((err) => setError(library.message(err)));
		}
	}, [item]);

	async function save() {
		try {
			await library.save({
				itemId: item?.id,
				category,
				agent: category === "settings" ? agent || undefined : undefined,
				name,
				content,
				confirmLiteralSecrets: confirmed,
			});
			toast.success("Library item saved.");
			await onSaved();
		} catch (err) {
			if (err === "SecretConfirmationRequired") {
				setNeedsConfirmation(true);
				setError("");
			} else {
				setError(library.message(err));
			}
		}
	}

	const missingSettingsAgent = category === "settings" && !agent;

	return (
		<Card aria-label="Library item editor" className="rounded-lg">
			<CardContent className="space-y-3 p-4">
				<div className="space-y-1">
					<h2 className="font-semibold">{item ? "Edit item" : "New item"}</h2>
					{sourceConfig ? (
						<p className="text-xs text-muted-foreground">
							Stored in{" "}
							{sourceConfig.kind === "ssh"
								? `SSH (${sourceConfig.remotePath ?? ""})`
								: sourceConfig.localPath || "default local library"}
						</p>
					) : null}
				</div>
				<div className="space-y-1.5">
					<Label htmlFor={`${id}-name`}>Name</Label>
					<Input
						id={`${id}-name`}
						value={name}
						onChange={(e) => setName(e.target.value)}
					/>
				</div>
				<div className="space-y-1.5">
					<Label htmlFor={`${id}-category`}>Category</Label>
					<Select
						disabled={!!item}
						value={category}
						onValueChange={(value) => {
							const next = value as Category;
							setCategory(next);
							if (next !== "settings") {
								setAgent("");
							}
						}}
					>
						<SelectTrigger id={`${id}-category`} className="w-full">
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							<SelectItem value="mcps">MCPs</SelectItem>
							<SelectItem value="skills">Skills</SelectItem>
							<SelectItem value="rules">Rules</SelectItem>
							<SelectItem value="settings">Settings</SelectItem>
						</SelectContent>
					</Select>
				</div>
				{category === "settings" ? (
					<div className="space-y-1.5">
						<Label htmlFor={`${id}-agent`}>Agent</Label>
						<Select
							disabled={!!item}
							value={agent}
							onValueChange={(value) => setAgent(value as AgentKind)}
						>
							<SelectTrigger id={`${id}-agent`} className="w-full">
								<SelectValue placeholder="Select an agent" />
							</SelectTrigger>
							<SelectContent>
								<SelectItem value="claude-code">Claude Code</SelectItem>
								<SelectItem value="codex">Codex</SelectItem>
								<SelectItem value="antigravity">Antigravity</SelectItem>
							</SelectContent>
						</Select>
					</div>
				) : null}
				<Toggle variant="outline" pressed={reveal} onPressedChange={setReveal}>
					{reveal ? "Hide secrets" : "Reveal secrets"}
				</Toggle>
				<CodeEditor
					ariaLabel="Library item content"
					value={content}
					onChange={(value) => {
						setContent(value);
						setConfirmed(false);
					}}
					language={
						category === "mcps" || category === "settings" ? "json" : "markdown"
					}
					secretSpans={spans}
					revealSecrets={reveal}
				/>
				{needsConfirmation ? (
					<div className="flex items-start gap-2">
						<Checkbox
							id={`${id}-confirm`}
							checked={confirmed}
							onCheckedChange={(checked) => setConfirmed(checked === true)}
						/>
						<Label htmlFor={`${id}-confirm`} className="font-normal">
							This item contains literal secrets. Consider using {`\${VAR}`}; I
							confirm storing them.
						</Label>
					</div>
				) : null}
				{error ? (
					<Alert variant="destructive">
						<AlertDescription>{error}</AlertDescription>
					</Alert>
				) : null}
				<div className="flex gap-2">
					<Button
						variant="outline"
						disabled={
							!name.trim() ||
							!content ||
							missingSettingsAgent ||
							(needsConfirmation && !confirmed)
						}
						onClick={() => void save()}
					>
						Save item
					</Button>
					<Button variant="outline" onClick={onClose}>
						Cancel
					</Button>
				</div>
			</CardContent>
		</Card>
	);
}
