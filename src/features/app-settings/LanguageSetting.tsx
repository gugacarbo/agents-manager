import { Languages } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
	getStoredLanguagePreference,
	type LanguagePreference,
	setLanguagePreference,
} from "@/lib/i18n";

const LANGUAGE_OPTIONS: readonly LanguagePreference[] = [
	"system",
	"en",
	"pt-BR",
];

export function LanguageSetting() {
	const { t, i18n } = useTranslation();
	const selected = getStoredLanguagePreference();

	return (
		<section aria-labelledby="language-heading">
			<h2
				id="language-heading"
				className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
			>
				{t("settings.language.heading")}
			</h2>
			<div className="mt-3 flex items-center justify-between gap-4 rounded-lg border border-border bg-card p-4">
				<div className="flex items-start gap-3">
					<div className="rounded-md bg-muted p-2 text-muted-foreground">
						<Languages className="size-4" aria-hidden="true" />
					</div>
					<div>
						<p className="text-sm font-medium">
							{t("settings.language.label")}
						</p>
						<p className="mt-1 text-sm text-muted-foreground">
							{t("settings.language.description")}
						</p>
					</div>
				</div>
				<fieldset className="flex shrink-0 items-center gap-1">
					<legend className="sr-only">{t("settings.language.label")}</legend>
					{LANGUAGE_OPTIONS.map((option) => (
						<Button
							key={option}
							type="button"
							size="sm"
							variant={selected === option ? "default" : "outline"}
							aria-pressed={selected === option}
							onClick={() => {
								setLanguagePreference(option);
								// i18n.languageChanged re-render comes via useTranslation; force a tick
								// so the pressed state follows the stored preference.
								void i18n.changeLanguage(
									i18n.resolvedLanguage ?? i18n.language,
								);
							}}
						>
							{t(`settings.language.options.${option}`)}
						</Button>
					))}
				</fieldset>
			</div>
		</section>
	);
}
