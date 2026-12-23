import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { Toggle } from "@/components/ui/toggle";
import { type ConfigDocument, configs } from "@/lib/ipc/configs";
import { useReportDirty } from "@/lib/unsaved/use-dirty-guard";
import { validateConfig } from "@/lib/utils/config-validation";
import { maskContent } from "@/lib/utils/editor-secrets";
import { hasJsonComments } from "@/lib/utils/jsonc";
import { ConfigPanels } from "./ConfigPanels";
import { ConflictBanner } from "./ConflictBanner";
import { PreviousVersions } from "./PreviousVersions";
import type { StructuredPatch } from "./StructuredEditor";
import { useConfigEditorActions } from "./use-config-editor-actions";

function ignoreDirty() {}

export function ConfigEditor({
	initial,
	onDirtyChange = ignoreDirty,
	onBaseChange,
}: {
	initial: ConfigDocument;
	onDirtyChange?: (dirty: boolean) => void;
	onBaseChange?: (base: ConfigDocument) => void;
}) {
	const { t } = useTranslation();
	const [mode, setMode] = useState<"raw" | "structured">("raw");
	const [source, setSource] = useState(initial.content);
	const [structured, setStructured] = useState<{
		patch: StructuredPatch;
		source: string;
	} | null>(null);
	const [structuredDirty, setStructuredDirty] = useState(false);
	const [formTouched, setFormTouched] = useState(false);
	const [base, setBase] = useState(initial);
	const [editorSpans, setEditorSpans] = useState(initial.secretSpans);
	const [draft, setDraft] = useState(initial.content);
	const [maskedDraft, setMaskedDraft] = useState(() =>
		maskContent(initial.content, initial.secretSpans),
	);
	const [reveal, setReveal] = useState(false);
	const [conflict, setConflict] = useState(false);
	const [reviewing, setReviewing] = useState(false);
	const [needsReview, setNeedsReview] = useState(false);
	const [reviewed, setReviewed] = useState<{
		draft: string;
		baseSha256: string;
	} | null>(null);
	const [error, setError] = useState("");
	const [busy, setBusy] = useState(false);
	const [tab, setTab] = useState<"editor" | "diff">("editor");
	const editorHeading = useRef<HTMLHeadingElement>(null);
	const baseRef = useRef(base);
	baseRef.current = base;
	useEffect(() => onBaseChange?.(base), [base, onBaseChange]);
	// Only unsaved work counts: opening the form or a preview that changed
	// nothing must not prompt on the way out.
	const unsaved = draft !== base.content || (structuredDirty && formTouched);
	useReportDirty(unsaved, onDirtyChange);
	const syntax = validateConfig(
		draft,
		base.entry.format,
		hasJsonComments(base.content),
	);
	useEffect(() => editorHeading.current?.focus(), []);
	useEffect(() => {
		let active = true;
		let stop: (() => void) | undefined;
		configs
			.watch(initial.entry.path, (hash) => {
				if (active && hash !== baseRef.current.sha256) {
					setConflict(true);
					setNeedsReview(true);
					setReviewing(false);
					setReviewed(null);
				}
			})
			.then((unlisten) => {
				if (active) stop = unlisten;
				else unlisten();
			})
			.catch((err) => {
				if (active)
					setError(
						t("configs.couldnotmonitorfile", {
							message: configs.message(err),
						}),
					);
			});
		return () => {
			active = false;
			stop?.();
		};
	}, [initial.entry.path, t]);
	const { reload, save, preview } = useConfigEditorActions({
		base,
		baseRef,
		draft,
		source,
		structured,
		setBase,
		setDraft,
		setEditorSpans,
		setMaskedDraft,
		setStructured,
		setStructuredDirty,
		setMode,
		setConflict,
		setNeedsReview,
		setReviewing,
		setReviewed,
		setError,
		setBusy,
		setTab,
	});
	const reviewConfirmed =
		reviewing &&
		reviewed !== null &&
		reviewed.draft === draft &&
		reviewed.baseSha256 === base.sha256;
	const canSave =
		draft !== base.content &&
		!syntax &&
		!conflict &&
		!busy &&
		!structuredDirty &&
		(!needsReview || reviewConfirmed);
	function onDraftChange(value: string) {
		setDraft(value);
		// Editing after entering review invalidates the confirmation: the
		// user must review the new diff before anything is overwritten.
		if (reviewed !== null && value !== reviewed.draft) {
			setReviewing(false);
		}
	}
	return (
		<section
			aria-label={t("configs.configurationediting")}
			className="space-y-4 rounded-xl border border-border bg-card p-4 sm:p-5"
		>
			<div className="flex flex-wrap items-start justify-between gap-3">
				<div className="min-w-0 space-y-1">
					<h2
						ref={editorHeading}
						tabIndex={-1}
						className="w-fit rounded-sm font-semibold wrap-anywhere"
					>
						{base.entry.label}
					</h2>
					<p className="font-mono text-xs text-muted-foreground wrap-anywhere">
						{base.entry.path}
					</p>
				</div>
				<div className="flex flex-wrap gap-2">
					<Toggle
						variant="outline"
						pressed={reveal}
						onPressedChange={setReveal}
					>
						{reveal ? t("configs.hidesecrets") : t("configs.revealsecrets")}
					</Toggle>
					<PreviousVersions
						base={base}
						reveal={reveal}
						disabled={busy || conflict || unsaved}
						onRestored={() => reload(false)}
					/>
					<Button disabled={!canSave} onClick={() => void save()}>
						{reviewing ? t("configs.confirmoverwrite") : t("configs.save")}
					</Button>
				</div>
			</div>
			<Separator />
			{error && (
				<Alert variant="destructive">
					<AlertDescription>{error}</AlertDescription>
				</Alert>
			)}
			{(conflict || (needsReview && !reviewing)) && (
				<ConflictBanner
					busy={busy}
					onReload={(review) => void reload(review)}
				/>
			)}
			{reviewing && <p role="status">{t("configs.reviewthediffagainstthe")}</p>}
			{(base.entry.category === "mcps" || base.entry.category === "settings") &&
				base.entry.format !== "markdown" &&
				mode === "raw" && (
					<Button
						variant="outline"
						disabled={busy || !!syntax}
						onClick={() => {
							setSource(draft);
							setStructuredDirty(true);
							setFormTouched(false);
							setTab("editor");
							setMode("structured");
						}}
					>
						{t("configs.structured")}
					</Button>
				)}
			{syntax && (
				<Alert variant="destructive">
					<AlertDescription>
						{t("configs.invalidformat", {
							format: base.entry.format,
							message: syntax,
						})}
					</AlertDescription>
				</Alert>
			)}
			<ConfigPanels
				base={base}
				draft={draft}
				maskedDraft={maskedDraft}
				editorSpans={editorSpans}
				reveal={reveal}
				setReveal={setReveal}
				busy={busy}
				conflict={conflict}
				mode={mode}
				source={source}
				tab={tab}
				setTab={setTab}
				preview={preview}
				setStructuredDirty={(dirty) => {
					setStructuredDirty(dirty);
					setFormTouched(dirty);
				}}
				setDraft={onDraftChange}
				setStructured={setStructured}
				setMaskedDraft={setMaskedDraft}
			/>
		</section>
	);
}
