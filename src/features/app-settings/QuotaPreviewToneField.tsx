import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Input } from "@/components/ui/input";
import {
	type GaugeTone,
	setProviderGaugeColors,
} from "@/lib/hooks/quota-gauge-colors";
import type { ProviderPreview } from "./quota-preview-data";

const HEX_RE = /^#[0-9a-fA-F]{6}$/;

/** One editable tone: swatch (28px) + label + hex text field, for paste/exact entry. */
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
	const hintId = useId();
	const [draft, setDraft] = useState<string | null>(null);
	const shown = draft ?? value;
	const valid = HEX_RE.test(shown);
	const apply = (next: string) => {
		if (!HEX_RE.test(next)) return;
		setProviderGaugeColors(provider.id, { [tone]: next });
		setDraft(null);
	};
	return (
		<span className="flex items-center gap-1.5">
			<span className="flex items-center gap-1">
				<input
					type="color"
					aria-label={`${provider.title} ${toneLabel}`}
					title={toneLabel}
					value={value}
					className="size-7 shrink-0 cursor-pointer rounded border border-border bg-transparent p-0"
					onChange={(e) => apply(e.target.value)}
				/>
				<span className="text-xs font-medium text-muted-foreground">
					{toneLabel}
				</span>
			</span>
			<Input
				type="text"
				aria-label={`${provider.title} ${toneLabel} hex`}
				aria-describedby={valid ? undefined : hintId}
				aria-invalid={!valid}
				value={shown}
				spellCheck={false}
				className="h-7 w-20 px-1.5 font-mono text-xs"
				onChange={(e) => {
					const next = e.target.value;
					setDraft(next);
					if (HEX_RE.test(next)) apply(next);
				}}
				onBlur={() => setDraft(null)}
				onKeyDown={(e) => {
					if (e.key === "Enter") apply(shown);
					if (e.key === "Escape") setDraft(null);
				}}
			/>
			{valid ? null : (
				<span id={hintId} className="sr-only">
					{t("settings.quota.preview.colors.invalidHex", {
						defaultValue: "Invalid hex — use #rrggbb.",
					})}
				</span>
			)}
		</span>
	);
}
