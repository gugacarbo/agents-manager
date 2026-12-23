import { MergeView } from "@codemirror/merge";
import { EditorState, type Extension } from "@codemirror/state";
import { lineNumbers } from "@codemirror/view";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { toDocumentText } from "@/lib/utils/document-text";
import {
	type EditorLanguage,
	languageExtension,
} from "@/lib/utils/editor-language";
import { editorHighlighting, editorTheme } from "@/lib/utils/editor-theme";
import { cn } from "@/lib/utils/utils";

interface DiffViewerProps {
	original: string;
	modified: string;
	language?: EditorLanguage;
	className?: string;
}

export function DiffViewer({
	original,
	modified,
	language = "json",
	className,
}: DiffViewerProps) {
	const { t } = useTranslation();
	const containerRef = useRef<HTMLDivElement | null>(null);
	const mergeRef = useRef<MergeView | null>(null);
	const docsRef = useRef({ original, modified });
	docsRef.current = { original, modified };

	useEffect(() => {
		const parent = containerRef.current;
		if (!parent) {
			return;
		}

		const sharedExtensions: Extension[] = [
			lineNumbers(),
			editorHighlighting,
			languageExtension(language),
			editorTheme,
			EditorState.readOnly.of(true),
		];

		const mergeView = new MergeView({
			a: {
				doc: toDocumentText(docsRef.current.original),
				extensions: sharedExtensions,
			},
			b: {
				doc: toDocumentText(docsRef.current.modified),
				extensions: sharedExtensions,
			},
			parent,
			highlightChanges: true,
			gutter: true,
		});
		mergeView.a.scrollDOM.tabIndex = 0;
		mergeView.b.scrollDOM.tabIndex = 0;

		mergeRef.current = mergeView;

		return () => {
			mergeRef.current = null;
			mergeView.destroy();
		};
	}, [language]);

	useEffect(() => {
		const merge = mergeRef.current;
		if (!merge) return;
		for (const [view, text] of [
			[merge.a, original],
			[merge.b, modified],
		] as const) {
			const next = toDocumentText(text);
			if (view.state.doc.toString() === next) continue;
			view.dispatch({
				changes: { from: 0, to: view.state.doc.length, insert: next },
			});
		}
	}, [modified, original]);

	return (
		<section
			ref={containerRef}
			aria-label={t("widgets.configurationdiffviewer")}
			className={cn(
				"min-h-64 overflow-hidden rounded-lg border border-border bg-card",
				className,
			)}
		/>
	);
}
