import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Toggle } from "@/components/ui/toggle";

function isComposite(value: string) {
	try {
		const parsed: unknown = JSON.parse(value);
		return typeof parsed === "object" && parsed !== null;
	} catch {
		return false;
	}
}
export function SettingsForm({
	settings,
	onChange,
	reveal: revealProp,
	onRevealChange,
}: {
	settings: Record<string, string>;
	onChange: (settings: Record<string, string>) => void;
	/** Controlled reveal shared with the editor's main toggle; falls
	 * back to local state when the parent does not control it. */
	reveal?: boolean;
	onRevealChange?: (reveal: boolean) => void;
}) {
	const { t } = useTranslation();
	const id = useId();
	const [key, setKey] = useState("");
	const [localReveal, setLocalReveal] = useState(false);
	const reveal = revealProp ?? localReveal;
	const setReveal = onRevealChange ?? setLocalReveal;
	// Decided once: a half-typed object must not turn into another control.
	const [composite] = useState(
		() =>
			new Set(
				Object.keys(settings).filter((name) =>
					isComposite(settings[name] ?? ""),
				),
			),
	);
	return (
		<div className="space-y-3">
			<div className="flex items-center justify-between">
				<h3 className="font-medium">{t("settings.title")}</h3>
				<Toggle
					variant="outline"
					size="sm"
					pressed={reveal}
					onPressedChange={setReveal}
				>
					{reveal ? t("configs.hidevalues") : t("configs.revealvalues")}
				</Toggle>
			</div>
			<FieldDescription className="text-xs">
				{t("configs.valuesusejsonsyntaxexisting")}
			</FieldDescription>
			{Object.entries(settings).map(([name, value]) => (
				<Field key={name} className="gap-1.5">
					<FieldLabel htmlFor={`${id}-setting-${name}`}>{name}</FieldLabel>
					{composite.has(name) ? (
						<Textarea
							id={`${id}-setting-${name}`}
							className="font-mono"
							rows={4}
							value={value}
							onChange={(event) =>
								onChange({ ...settings, [name]: event.target.value })
							}
						/>
					) : (
						<Input
							id={`${id}-setting-${name}`}
							className="font-mono"
							type={reveal ? "text" : "password"}
							value={value}
							onChange={(event) =>
								onChange({ ...settings, [name]: event.target.value })
							}
						/>
					)}
					<Button
						variant="outline"
						size="sm"
						onClick={() => {
							const next = { ...settings };
							delete next[name];
							onChange(next);
						}}
					>
						{t("configs.removesetting")}
					</Button>
				</Field>
			))}
			<div className="flex items-end gap-2">
				<Field className="flex-1 gap-1.5">
					<FieldLabel htmlFor={`${id}-new-key`}>
						{t("configs.newsettingkey")}
					</FieldLabel>
					<Input
						id={`${id}-new-key`}
						value={key}
						onChange={(event) => setKey(event.target.value)}
					/>
				</Field>
				<Button
					variant="outline"
					disabled={!key.trim() || key in settings}
					onClick={() => {
						onChange({ ...settings, [key]: '""' });
						setKey("");
					}}
				>
					{t("configs.addsetting")}
				</Button>
			</div>
		</div>
	);
}
