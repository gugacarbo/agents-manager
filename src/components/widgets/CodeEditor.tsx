import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import {
	Annotation,
	Compartment,
	EditorState,
	type Extension,
	Transaction,
} from "@codemirror/state";
import { EditorView, keymap, lineNumbers } from "@codemirror/view";
import { useEffect, useRef, useState } from "react";
import { toDocumentSpans, toDocumentText } from "@/lib/utils/document-text";
import {
	type EditorLanguage,
	languageExtension,
} from "@/lib/utils/editor-language";
import {
	redactSecrets,
	type SecretSpan,
	secretField,
	setSecretSpans,
	setSecretsVisible,
} from "@/lib/utils/editor-secrets";
import { editorHighlighting, editorTheme } from "@/lib/utils/editor-theme";
import { cn } from "@/lib/utils/utils";

const EMPTY_SPANS: SecretSpan[] = [];
const externalUpdate = Annotation.define<boolean>();

interface CodeEditorProps {
	value: string;
	language?: EditorLanguage;
	readOnly?: boolean;
	onChange?: (nextValue: string, maskedValue: string) => void;
	className?: string;
	ariaLabel?: string;
	secretSpans?: SecretSpan[];
	revealSecrets?: boolean;
}

export function CodeEditor({
	value,
	language = "json",
	readOnly = false,
	onChange,
	className,
	ariaLabel = "Configuration editor",
	secretSpans = EMPTY_SPANS,
	revealSecrets = false,
}: CodeEditorProps) {
	const containerRef = useRef<HTMLDivElement | null>(null);
	const viewRef = useRef<EditorView | null>(null);
	const onChangeRef = useRef(onChange);
	const valueRef = useRef(value);
	const spansRef = useRef(secretSpans);
	const revealRef = useRef(revealSecrets);
	const readOnlyRef = useRef(readOnly);
	const [readOnlyCompartment] = useState(() => new Compartment());
	readOnlyRef.current = readOnly;
	revealRef.current = revealSecrets;
	valueRef.current = value;

	useEffect(() => {
		onChangeRef.current = onChange;
	}, [onChange]);

	useEffect(() => {
		const parent = containerRef.current;
		if (!parent) {
			return;
		}

		const doc = toDocumentText(valueRef.current);
		const secrets = secretField(
			doc,
			toDocumentSpans(valueRef.current, spansRef.current),
			revealRef.current,
		);
		const extensions: Extension[] = [
			lineNumbers(),
			secrets,
			history(),
			editorHighlighting,
			keymap.of([...defaultKeymap, ...historyKeymap]),
			languageExtension(language),
			editorTheme,
			EditorView.contentAttributes.of({ "aria-label": ariaLabel }),
			readOnlyCompartment.of(EditorState.readOnly.of(readOnlyRef.current)),
			EditorView.updateListener.of((update) => {
				if (
					update.docChanged &&
					update.transactions.some(
						(transaction) => !transaction.annotation(externalUpdate),
					)
				) {
					const content = update.state.doc.toString();
					const masked = redactSecrets(
						content,
						update.state.field(secrets).ranges,
					);
					// Give back the separator the file already uses.
					const restore = valueRef.current.includes("\r\n")
						? (text: string) => text.replaceAll("\n", "\r\n")
						: (text: string) => text;
					onChangeRef.current?.(restore(content), restore(masked));
				}
			}),
		];

		const view = new EditorView({
			state: EditorState.create({
				doc,
				extensions,
			}),
			parent,
		});
		view.scrollDOM.tabIndex = 0;

		viewRef.current = view;

		return () => {
			view.destroy();
			viewRef.current = null;
		};
	}, [ariaLabel, readOnlyCompartment, language]);

	useEffect(() => {
		viewRef.current?.dispatch({
			effects: readOnlyCompartment.reconfigure(
				EditorState.readOnly.of(readOnly),
			),
		});
	}, [readOnlyCompartment, readOnly]);

	useEffect(() => {
		viewRef.current?.dispatch({ effects: setSecretsVisible.of(revealSecrets) });
	}, [revealSecrets]);

	useEffect(() => {
		const view = viewRef.current;
		const next = toDocumentText(value);
		if (view && view.state.doc.toString() !== next) {
			view.dispatch({
				changes: { from: 0, to: view.state.doc.length, insert: next },
				annotations: [
					externalUpdate.of(true),
					Transaction.addToHistory.of(false),
				],
			});
		}
	}, [value]);

	// Declared after the value effect: new spans describe the new content.
	useEffect(() => {
		spansRef.current = secretSpans;
		viewRef.current?.dispatch({
			effects: setSecretSpans.of(
				toDocumentSpans(valueRef.current, secretSpans),
			),
		});
	}, [secretSpans]);

	return (
		<div
			ref={containerRef}
			className={cn(
				"min-h-64 overflow-hidden rounded-lg border border-border bg-card",
				className,
			)}
		/>
	);
}

export { DiffViewer } from "./DiffViewer";
export type { EditorLanguage };
