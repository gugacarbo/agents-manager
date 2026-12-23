import { commands } from "@/bindings/tauri";
import { isTauriRuntime } from "./agents";

type LanguageSource = {
	language: string;
	resolvedLanguage?: string;
	on: (event: "languageChanged", listener: (language: string) => void) => void;
};

async function setNativeLanguage(language: string): Promise<void> {
	if (!isTauriRuntime()) return;
	await commands.setNativeLanguage(language);
}

/**
 * Keeps the texts drawn by the operating system (tray tooltips and menu) in the language the
 * interface renders: once at startup and on every change.
 */
export function startNativeLanguageSync(source: LanguageSource): void {
	const send = (language: string) => {
		void setNativeLanguage(language).catch(() => {
			/* The native texts keep the last saved language. */
		});
	};
	source.on("languageChanged", send);
	send(source.resolvedLanguage ?? source.language);
}
