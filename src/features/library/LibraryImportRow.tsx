import { useId, useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
	NativeSelect,
	NativeSelectOption,
} from "@/components/ui/native-select";
import type {
	ImportConflictAction,
	LibraryImportCandidate,
} from "@/lib/library";
import {
	type CandidateDraft,
	formatAgentLabel,
	formatCategoryLabel,
	formatSourceLabel,
} from "./libraryImportUtils";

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
	const id = useId();
	const [showPreview, setShowPreview] = useState(false);
	const showConflictControls =
		candidate.conflictStatus === "existing" || isDuplicate || draft.selected;

	return (
		<li className="space-y-3 p-3">
			<div className="flex flex-wrap items-start justify-between gap-3">
				<div className="flex min-w-0 flex-1 items-start gap-3">
					<Checkbox
						id={`${id}-select`}
						checked={draft.selected}
						aria-label={`Select ${candidate.name}`}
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
								{formatCategoryLabel(candidate.category)}
							</Badge>
							{candidate.conflictStatus === "new" ? (
								<Badge variant="success">New</Badge>
							) : (
								<Badge variant="default">Exists in library</Badge>
							)}
							{isDuplicate && (
								<Badge className="bg-destructive/15 text-destructive ring-destructive/30">
									Duplicate in selection
								</Badge>
							)}
							{candidate.hasLiteralSecrets && (
								<Badge className="bg-destructive/15 text-destructive ring-destructive/30">
									Contains secrets
								</Badge>
							)}
						</div>
						<p className="text-xs text-muted-foreground">
							{formatAgentLabel(candidate.agent)} ·{" "}
							{formatSourceLabel(candidate)}
						</p>
						<p className="break-all text-xs text-muted-foreground">
							{candidate.sourcePath}
						</p>
					</div>
				</div>
				<Button
					size="sm"
					variant="ghost"
					onClick={() => setShowPreview((prev) => !prev)}
				>
					{showPreview ? "Hide preview" : "Preview"}
				</Button>
			</div>

			{showConflictControls && (
				<div className="flex flex-wrap items-end gap-3 pl-7">
					<div className="space-y-1">
						<Label htmlFor={`${id}-action`} className="text-xs">
							Conflict action
						</Label>
						<NativeSelect
							id={`${id}-action`}
							size="sm"
							aria-label={`Conflict action for ${candidate.name}`}
							value={draft.conflictAction}
							onChange={(e) =>
								onChange({
									...draft,
									conflictAction: e.target.value as ImportConflictAction,
								})
							}
						>
							<NativeSelectOption value="skip">Skip</NativeSelectOption>
							<NativeSelectOption value="overwrite">
								Overwrite
							</NativeSelectOption>
							<NativeSelectOption value="rename">Rename</NativeSelectOption>
						</NativeSelect>
					</div>
					{draft.conflictAction === "rename" && (
						<div className="min-w-48 flex-1 space-y-1">
							<Label htmlFor={`${id}-rename`} className="text-xs">
								New name
							</Label>
							<Input
								id={`${id}-rename`}
								aria-label={`New name for ${candidate.name}`}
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

			{showPreview && (
				<pre className="ml-7 max-h-56 overflow-auto rounded-md border border-border bg-muted/40 p-3 text-xs text-foreground">
					{candidate.previewContent}
				</pre>
			)}
		</li>
	);
}
