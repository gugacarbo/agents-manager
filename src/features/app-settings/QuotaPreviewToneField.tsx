import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Input } from "@/components/ui/input";
import {
	type GaugeTone,
	setProviderGaugeColors,
} from "@/lib/hooks/quota-gauge-colors";
import type { ProviderPreview } from "./quota-preview-data";

const HEX_RE = /^#[0-9a-fA-F]{6}$/;

/** Compact labeled color swatch and exact hex field for one provider tone. */
export function ToneField({
	provider,
	tone,
	toneLabel,
	value,
}: {
	provider: ProviderPreview;
	tone: GaugeTone;
	toneLabel: string;
	value: string;
}) {
	const { t } = useTranslation();
	const fieldId = useId();
	const colorId = `${fieldId}-color`;
	const hintId = `${fieldId}-hint`;
	const [draft, setDraft] = useState<string | null>(null);
	const shown = draft ?? value;
	const valid = HEX_RE.test(shown);
	const apply = (next: string) => {
		if (!HEX_RE.test(next)) return;
		setProviderGaugeColors(provider.id, { [tone]: next });
		setDraft(null);
	};
	return (
		<span className="min-w-0 space-y-1">
			<label
				htmlFor={colorId}
				className="block text-2xs font-medium text-muted-foreground"
			>
				{toneLabel}
			</label>
			<span className="flex items-center gap-1.5">
				<input
					id={colorId}
					type="color"
					aria-label={`${provider.title} ${toneLabel}`}
					title={toneLabel}
					value={value}
					className="size-7 shrink-0 cursor-pointer rounded border border-border bg-transparent p-0"
					onChange={(event) => apply(event.target.value)}
				/>
				<Input
					type="text"
					name={`${provider.id}-${tone}-hex`}
					autoComplete="off"
					aria-label={t("settings.quota.preview.colors.hexField", {
						provider: provider.title,
						tone: toneLabel,
					})}
					aria-describedby={valid ? undefined : hintId}
					aria-invalid={!valid}
					value={shown}
					spellCheck={false}
					className="h-7 w-full min-w-0 px-1.5 font-mono text-xs"
					onChange={(event) => {
						const next = event.target.value;
						setDraft(next);
						if (HEX_RE.test(next)) apply(next);
					}}
					onBlur={() => setDraft(null)}
					onKeyDown={(event) => {
						if (event.key === "Enter") apply(shown);
						if (event.key === "Escape") setDraft(null);
					}}
				/>
			</span>
			{valid ? null : (
				<span id={hintId} aria-live="polite" className="sr-only">
					{t("settings.quota.preview.colors.invalidHex", {
						defaultValue: "Invalid hex — use #rrggbb.",
					})}
				</span>
			)}
		</span>
	);
}
