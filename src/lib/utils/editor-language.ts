import { json } from "@codemirror/lang-json";
import { markdown } from "@codemirror/lang-markdown";
import type { Extension } from "@codemirror/state";

export type EditorLanguage = "json" | "toml" | "markdown";

export function languageExtension(language: EditorLanguage): Extension {
	return language === "json" ? json() : markdown();
}
