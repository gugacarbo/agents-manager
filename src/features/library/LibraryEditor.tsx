import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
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
import { i18n } from "@/lib/i18n";
import { errorCode } from "@/lib/ipc/ipc-errors";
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
	const { t } = useTranslation();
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
			toast.success(i18n.t("library.libraryitemsaved"));
			await onSaved();
		} catch (err) {
			if (errorCode(err) === "SecretConfirmationRequired") {
				setNeedsConfirmation(true);
				setError("");
			} else {
				setError(library.message(err));
			}
		}
	}

	const missingSettingsAgent = category === "settings" && !agent;

	return (
		<Card aria-label={t("library.libraryitemeditor")} className="rounded-lg">
			<CardContent className="space-y-3 p-4">
				<div className="space-y-1">
					<h2 className="font-semibold">
						{item ? t("library.edititem") : t("library.newitem")}
					</h2>
					{sourceConfig ? (
						<p className="text-xs text-muted-foreground">
							{t("library.storedin", {
								path:
									sourceConfig.kind === "ssh"
										? `SSH (${sourceConfig.remotePath ?? ""})`
										: sourceConfig.localPath ||
											t("library.defaultlocallibrary"),
							})}
						</p>
					) : null}
				</div>
				<div className="space-y-1.5">
					<Label htmlFor={`${id}-name`}>{t("library.name")}</Label>
					<Input
						id={`${id}-name`}
						value={name}
						onChange={(e) => setName(e.target.value)}
					/>
				</div>
				<div className="space-y-1.5">
					<Label htmlFor={`${id}-category`}>{t("library.category")}</Label>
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
							<SelectItem value="mcps">{t("library.mcps")}</SelectItem>
							<SelectItem value="skills">{t("library.skills")}</SelectItem>
							<SelectItem value="rules">{t("library.rules")}</SelectItem>
							<SelectItem value="settings">{t("settings.title")}</SelectItem>
						</SelectContent>
					</Select>
				</div>
				{category === "settings" ? (
					<div className="space-y-1.5">
						<Label htmlFor={`${id}-agent`}>{t("library.agent")}</Label>
						<Select
							disabled={!!item}
							value={agent}
							onValueChange={(value) => setAgent(value as AgentKind)}
						>
							<SelectTrigger id={`${id}-agent`} className="w-full">
								<SelectValue placeholder={t("library.selectanagent")} />
							</SelectTrigger>
							<SelectContent>
								<SelectItem value="claude-code">
									{t("library.claudecode")}
								</SelectItem>
								<SelectItem value="codex">
									{t("accounts.codex.title")}
								</SelectItem>
								<SelectItem value="antigravity">
									{t("library.antigravity")}
								</SelectItem>
							</SelectContent>
						</Select>
					</div>
				) : null}
				<Toggle variant="outline" pressed={reveal} onPressedChange={setReveal}>
					{reveal ? t("patterns.hidesecrets") : t("patterns.revealsecrets")}
				</Toggle>
				<CodeEditor
					ariaLabel={t("library.libraryitemcontent")}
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
							{t("library.literalsecretsconfirmitem", {
								example: `${"$"}VAR`,
							})}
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
						{t("library.saveitem")}
					</Button>
					<Button variant="outline" onClick={onClose}>
						{t("accounts.common.cancel")}
					</Button>
				</div>
			</CardContent>
		</Card>
	);
}
