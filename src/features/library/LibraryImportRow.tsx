import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
	Collapsible,
	CollapsibleContent,
	CollapsibleTrigger,
} from "@/components/ui/collapsible";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import type {
	ImportConflictAction,
	LibraryImportCandidate,
} from "@/lib/ipc/library";
import { detectSecretSpans, maskedConfig } from "@/lib/utils/editor-secrets";
import {
	type CandidateDraft,
	formatAgentLabel,
	getCategoryLabelKey,
	getImportSourceLabel,
} from "./library-import-utils";

interface LibraryImportRowProps {
	candidate: LibraryImportCandidate;
	draft: CandidateDraft;
	isDuplicate: boolean;
	onChange: (next: CandidateDraft) => void;
}

export function LibraryImportRow({
	candidate,
	draft,
	isDuplicate,
	onChange,
}: LibraryImportRowProps) {
	const { t } = useTranslation();
	const id = useId();
	const [showPreview, setShowPreview] = useState(false);
	const [revealSecrets, setRevealSecrets] = useState(false);
	const previewText =
		candidate.hasLiteralSecrets && !revealSecrets
			? maskedConfig(
					candidate.previewContent,
					detectSecretSpans(candidate.previewContent),
				)
			: candidate.previewContent;
	const showConflictControls =
		candidate.conflictStatus === "existing" || isDuplicate || draft.selected;
	const sourceLabel = getImportSourceLabel(candidate);
	const sourceLabelText =
		sourceLabel.labelKey === "library.global"
			? t(sourceLabel.labelKey)
			: t(sourceLabel.labelKey, { name: sourceLabel.name });

	return (
		<li className="p-3">
			<Collapsible
				open={showPreview}
				onOpenChange={setShowPreview}
				className="space-y-3"
			>
				<div className="flex flex-wrap items-start justify-between gap-3">
					<div className="flex min-w-0 flex-1 items-start gap-3">
						<Checkbox
							id={`${id}-select`}
							checked={draft.selected}
							aria-label={t("library.selectitem", { name: candidate.name })}
							onCheckedChange={(checked) =>
								onChange({ ...draft, selected: checked === true })
							}
							className="mt-1"
						/>
						<div className="min-w-0 flex-1 space-y-1">
							<div className="flex flex-wrap items-center gap-2">
								<Label
									htmlFor={`${id}-select`}
									className="cursor-pointer font-medium text-foreground"
								>
									{candidate.name}
								</Label>
								<Badge variant="muted">
									{t(getCategoryLabelKey(candidate.category))}
								</Badge>
								{candidate.conflictStatus === "new" ? (
									<Badge variant="success">{t("library.new")}</Badge>
								) : (
									<Badge variant="default">
										{t("library.existsinlibrary")}
									</Badge>
								)}
								{isDuplicate && (
									<Badge className="bg-destructive/15 text-destructive ring-destructive/30">
										{t("library.duplicateinselection")}
									</Badge>
								)}
								{candidate.hasLiteralSecrets && (
									<Badge className="bg-destructive/15 text-destructive ring-destructive/30">
										{t("library.containssecrets")}
									</Badge>
								)}
							</div>
							<p className="text-xs text-muted-foreground">
								{formatAgentLabel(candidate.agent)} · {sourceLabelText}
							</p>
							<p className="break-all text-xs text-muted-foreground">
								{candidate.sourcePath}
							</p>
						</div>
					</div>
					<CollapsibleTrigger asChild>
						<Button size="sm" variant="ghost">
							{showPreview ? t("library.hidepreview") : t("library.preview")}
						</Button>
					</CollapsibleTrigger>
				</div>

				{showConflictControls && (
					<div className="flex flex-wrap items-end gap-3 pl-7">
						<div className="space-y-1">
							<Label htmlFor={`${id}-action`} className="text-xs">
								{t("library.conflictaction")}
							</Label>
							<Select
								value={draft.conflictAction}
								onValueChange={(action) =>
									onChange({
										...draft,
										conflictAction: action as ImportConflictAction,
									})
								}
							>
								<SelectTrigger
									id={`${id}-action`}
									size="sm"
									aria-label={t("library.conflictactionfor", {
										name: candidate.name,
									})}
								>
									<SelectValue />
								</SelectTrigger>
								<SelectContent>
									<SelectItem value="skip">{t("library.skip")}</SelectItem>
									<SelectItem value="overwrite">
										{t("library.overwrite")}
									</SelectItem>
									<SelectItem value="rename">{t("library.rename")}</SelectItem>
								</SelectContent>
							</Select>
						</div>
						{draft.conflictAction === "rename" && (
							<div className="min-w-48 flex-1 space-y-1">
								<Label htmlFor={`${id}-rename`} className="text-xs">
									{t("library.newname")}
								</Label>
								<Input
									id={`${id}-rename`}
									aria-label={t("library.newnamefor", {
										name: candidate.name,
									})}
									value={draft.customName}
									onChange={(e) =>
										onChange({
											...draft,
											customName: e.target.value,
										})
									}
								/>
							</div>
						)}
					</div>
				)}

				<CollapsibleContent className="ml-7 space-y-2">
					{candidate.hasLiteralSecrets && (
						<Button
							size="sm"
							variant="outline"
							aria-pressed={revealSecrets}
							onClick={() => setRevealSecrets((value) => !value)}
						>
							{revealSecrets
								? t("configs.hidevalues")
								: t("configs.revealvalues")}
						</Button>
					)}
					<pre className="max-h-56 overflow-auto rounded-md border border-border bg-muted/40 p-3 text-xs text-foreground">
						{previewText}
					</pre>
				</CollapsibleContent>
			</Collapsible>
		</li>
	);
}
