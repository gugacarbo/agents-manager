import i18next, { type i18n as I18nInstance } from "i18next";
import { initReactI18next } from "react-i18next";
import enTranslation from "@/locales/en/translation.json";
import ptBrTranslation from "@/locales/pt-BR/translation.json";

/** Language the interface resolves to: bundled catalogs only (SPEC-0020). */
type SupportedLanguage = "en" | "pt-BR";

/** User preference: follow the system, or pin one bundled language. */
export type LanguagePreference = "system" | SupportedLanguage;

const LANGUAGE_STORAGE_KEY = "app-language";
const LANGUAGE_CHANGED_EVENT = "app-language-changed";

export const defaultNS = "translation" as const;

export const resources = {
	en: { translation: enTranslation },
	"pt-BR": { translation: ptBrTranslation },
} as const;

const supportedLanguages: readonly SupportedLanguage[] = ["en", "pt-BR"];

function isSupportedLanguage(
	value: string | null | undefined,
): value is SupportedLanguage {
	return value === "en" || value === "pt-BR";
}

/**
 * Resolves the bundled language for a system locale tag: pt-BR only when the
 * system language is Brazilian Portuguese; English otherwise.
 */
function detectSystemLanguage(
	localeTag: string | null | undefined,
): SupportedLanguage {
	if (!localeTag) return "en";
	const normalized = localeTag.toLowerCase().replace("_", "-");
	return normalized === "pt-br" || normalized.startsWith("pt-br-")
		? "pt-BR"
		: "en";
}

function systemLocaleTag(): string | null {
	try {
		return (
			(typeof navigator !== "undefined" && navigator.language) ||
			(typeof navigator !== "undefined" && navigator.languages?.[0]) ||
			null
		);
	} catch {
		return null;
	}
}

/** Reads the saved preference; any failure falls back to following the system. */
export function getStoredLanguagePreference(): LanguagePreference {
	try {
		const raw = localStorage.getItem(LANGUAGE_STORAGE_KEY);
		if (raw === "system" || isSupportedLanguage(raw)) return raw;
	} catch {
		/* Storage unavailable: fall through to the default. */
	}
	return "system";
}

/** Resolves a preference to the language the interface should render. */
function resolveLanguage(preference: LanguagePreference): SupportedLanguage {
	return preference === "system"
		? detectSystemLanguage(systemLocaleTag())
		: preference;
}

function syncDocumentLanguage(language: string): void {
	try {
		document.documentElement.lang = language;
	} catch {
		/* No document (pure test env): nothing to sync. */
	}
}

void i18next.use(initReactI18next).init({
	resources,
	lng: resolveLanguage(getStoredLanguagePreference()),
	fallbackLng: "en",
	supportedLngs: [...supportedLanguages],
	nonExplicitSupportedLngs: true,
	defaultNS,
	ns: [defaultNS],
	initAsync: false,
	interpolation: { escapeValue: false },
	returnNull: false,
});

syncDocumentLanguage(i18next.resolvedLanguage ?? i18next.language);

i18next.on("languageChanged", (language) => {
	syncDocumentLanguage(language);
});

/** Persists the preference and applies it now; other windows follow via `storage`. */
export function setLanguagePreference(preference: LanguagePreference): void {
	try {
		localStorage.setItem(LANGUAGE_STORAGE_KEY, preference);
	} catch {
		/* Storage unavailable: apply for this session only. */
	}
	void i18next.changeLanguage(resolveLanguage(preference));
	try {
		window.dispatchEvent(new CustomEvent(LANGUAGE_CHANGED_EVENT));
	} catch {
		/* No window (pure test env). */
	}
}

if (typeof window !== "undefined") {
	window.addEventListener("storage", (event) => {
		if (event.key !== LANGUAGE_STORAGE_KEY) return;
		void i18next.changeLanguage(resolveLanguage(getStoredLanguagePreference()));
	});
	window.addEventListener(LANGUAGE_CHANGED_EVENT, () => {
		// Same-window propagation for components that read the preference directly.
		void i18next.changeLanguage(resolveLanguage(getStoredLanguagePreference()));
	});
}

/** The shared i18next instance (initialized synchronously above). */
export const i18n: I18nInstance = i18next;
