import { useId } from "react";
import { useTranslation } from "react-i18next";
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
import type {
	AgentKind,
	Category,
	LibraryItem,
	LibrarySourceConfig,
} from "@/lib/ipc/library";
import { useReportDirty } from "@/lib/unsaved/use-dirty-guard";
import { useLibraryEditor } from "./use-library-editor";

interface LibraryEditorProps {
	item: LibraryItem | null;
	sourceConfig?: LibrarySourceConfig | null;
	onClose: () => void;
	onSaved: () => Promise<void>;
	onDirtyChange?: (dirty: boolean) => void;
}

function ignoreDirty() {}

export function LibraryEditor({
	item,
	sourceConfig,
	onClose,
	onSaved,
	onDirtyChange = ignoreDirty,
}: LibraryEditorProps) {
	const { t } = useTranslation();
	const id = useId();
	const editor = useLibraryEditor({ item, onSaved });
	useReportDirty(editor.dirty, onDirtyChange);
	const missingSettingsAgent = editor.category === "settings" && !editor.agent;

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
						value={editor.name}
						disabled={!editor.loaded}
						onChange={(e) => editor.setName(e.target.value)}
					/>
				</div>
				<div className="space-y-1.5">
					<Label htmlFor={`${id}-category`}>{t("library.category")}</Label>
					<Select
						disabled={!!item}
						value={editor.category}
						onValueChange={(value) => {
							const next = value as Category;
							editor.setCategory(next);
							if (next !== "settings") {
								editor.setAgent("");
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
				{editor.category === "settings" ? (
					<div className="space-y-1.5">
						<Label htmlFor={`${id}-agent`}>{t("library.agent")}</Label>
						<Select
							disabled={!!item}
							value={editor.agent}
							onValueChange={(value) => editor.setAgent(value as AgentKind)}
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
				<Toggle
					variant="outline"
					pressed={editor.reveal}
					onPressedChange={editor.setReveal}
				>
					{editor.reveal
						? t("patterns.hidesecrets")
						: t("patterns.revealsecrets")}
				</Toggle>
				<CodeEditor
					ariaLabel={t("library.libraryitemcontent")}
					value={editor.content}
					readOnly={!editor.loaded}
					onChange={(value) => {
						editor.setDraftContent(value);
						editor.setConfirmed(false);
					}}
					language={
						editor.category === "mcps" || editor.category === "settings"
							? "json"
							: "markdown"
					}
					secretSpans={editor.spans}
					revealSecrets={editor.reveal}
				/>
				{editor.needsConfirmation ? (
					<div className="flex items-start gap-2">
						<Checkbox
							id={`${id}-confirm`}
							checked={editor.confirmed}
							onCheckedChange={(checked) =>
								editor.setConfirmed(checked === true)
							}
						/>
						<Label htmlFor={`${id}-confirm`} className="font-normal">
							{t("library.literalsecretsconfirmitem", {
								example: `${"$"}VAR`,
							})}
						</Label>
					</div>
				) : null}
				{editor.error ? (
					<Alert variant="destructive">
						<AlertDescription>{editor.error}</AlertDescription>
					</Alert>
				) : null}
				<div className="flex gap-2">
					<Button
						variant="outline"
						disabled={
							!editor.loaded ||
							editor.saving ||
							!editor.name.trim() ||
							!editor.content ||
							missingSettingsAgent ||
							(editor.needsConfirmation && !editor.confirmed)
						}
						onClick={editor.save}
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
