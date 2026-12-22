import { useTranslation } from "react-i18next";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { CodeEditor, DiffViewer } from "@/components/widgets/CodeEditor";
import type { ConfigDocument } from "@/lib/ipc/configs";
import { detectSecretSpans, maskedConfig } from "@/lib/utils/editor-secrets";
import { StructuredEditor, type StructuredPatch } from "./StructuredEditor";

type Props = {
	base: ConfigDocument;
	draft: string;
	maskedDraft: string;
	editorSpans: ConfigDocument["secretSpans"];
	reveal: boolean;
	setReveal: (value: boolean) => void;
	busy: boolean;
	conflict: boolean;
	mode: "raw" | "structured";
	source: string;
	tab: "editor" | "diff";
	setTab: (value: "editor" | "diff") => void;
	preview: (patch: StructuredPatch, toRaw: boolean) => Promise<void>;
	setStructuredDirty: (value: boolean) => void;
	setDraft: (value: string) => void;
	setStructured: (value: null) => void;
	setMaskedDraft: (value: string) => void;
};
export function ConfigPanels({
	base,
	draft,
	maskedDraft,
	editorSpans,
	reveal,
	setReveal,
	busy,
	conflict,
	mode,
	source,
	tab,
	setTab,
	preview,
	setStructuredDirty,
	setDraft,
	setStructured,
	setMaskedDraft,
}: Props) {
	const { t } = useTranslation();
	return (
		<>
			<Tabs
				value={tab}
				onValueChange={(value) => {
					if (value === "editor" || value === "diff") {
						setTab(value);
					}
				}}
				className="lg:hidden"
			>
				<TabsList aria-label={t("configs.configurationviews")}>
					<TabsTrigger id="config-tab-editor" value="editor">
						{t("configs.editor")}
					</TabsTrigger>
					<TabsTrigger id="config-tab-diff" value="diff">
						{t("configs.diff")}
					</TabsTrigger>
				</TabsList>
			</Tabs>
			<div className="grid gap-4 lg:grid-cols-2">
				<div
					id="config-panel-editor"
					role="tabpanel"
					aria-labelledby="config-tab-editor"
					className={tab === "editor" ? "min-w-0" : "hidden min-w-0 lg:block"}
				>
					<h3 className="mb-2 text-sm font-medium">{t("configs.editor")}</h3>
					{mode === "structured" &&
					base.entry.format !== "markdown" &&
					(base.entry.category === "mcps" ||
						base.entry.category === "settings") ? (
						<StructuredEditor
							content={source}
							format={base.entry.format}
							agent={base.entry.agent}
							category={base.entry.category}
							reveal={reveal}
							onRevealChange={setReveal}
							busy={busy || conflict}
							onPreview={preview}
							onChange={() => setStructuredDirty(true)}
						/>
					) : (
						<CodeEditor
							value={draft}
							readOnly={busy}
							onChange={(content) => {
								setDraft(content);
								setStructured(null);
								// Re-detect over the local draft so secrets typed
								// during editing never reach the Diff unmasked.
								setMaskedDraft(
									maskedConfig(content, detectSecretSpans(content)),
								);
							}}
							language={base.entry.format}
							secretSpans={editorSpans}
							revealSecrets={reveal}
							className="demo-editor-height"
						/>
					)}
				</div>
				<div
					id="config-panel-diff"
					role="tabpanel"
					aria-labelledby="config-tab-diff"
					className={tab === "diff" ? "min-w-0" : "hidden min-w-0 lg:block"}
				>
					<h3 className="mb-2 text-sm font-medium">
						{t("configs.diffagainstdisk")}
					</h3>
					<DiffViewer
						original={
							reveal
								? base.content
								: maskedConfig(base.content, base.secretSpans)
						}
						modified={reveal ? draft : maskedDraft}
						language={base.entry.format}
						className="demo-editor-height"
					/>
				</div>
			</div>
		</>
	);
}
