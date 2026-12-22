import { X } from "lucide-react";
import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Toggle } from "@/components/ui/toggle";
import { type EnvVar, envVar } from "@/lib/utils/structured";
import { McpFieldRow } from "./McpFieldRow";

interface McpEnvFieldsProps {
	variables: EnvVar[];
	error?: string;
	disabled?: boolean;
	onChange: (variables: EnvVar[]) => void;
}

export function McpEnvFields({
	variables,
	error,
	disabled = false,
	onChange,
}: McpEnvFieldsProps) {
	const { t } = useTranslation();
	const formId = useId();
	const [reveal, setReveal] = useState(false);
	const fields = `${formId}-env`;
	const keys = variables.map((variable) => variable.key.trim());

	function isInvalidKey(index: number) {
		const key = keys[index];
		return Boolean(error) && (!key || keys.indexOf(key) !== index);
	}

	function update(index: number, key: string, value: string) {
		onChange(
			variables.map((variable, i) =>
				i === index ? envVar(key, value) : variable,
			),
		);
	}

	return (
		<McpFieldRow
			label={t("configs.environment")}
			error={error}
			errorId={`${fields}-error`}
		>
			{variables.map((variable, index) => (
				<div
					// biome-ignore lint/suspicious/noArrayIndexKey: Entries are append-only while editing.
					key={index}
					className="flex items-center gap-2"
				>
					<Input
						className="min-w-0 flex-1 font-mono"
						disabled={disabled}
						placeholder={t("configs.key")}
						aria-invalid={isInvalidKey(index) ? true : undefined}
						aria-describedby={
							isInvalidKey(index) ? `${fields}-error` : undefined
						}
						aria-label={t("configs.environmentkey", { count: index + 1 })}
						value={variable.key}
						onChange={(event) =>
							update(index, event.target.value, variable.value)
						}
					/>
					<Input
						className="min-w-0 flex-1 font-mono"
						disabled={disabled}
						type={reveal ? "text" : "password"}
						placeholder={t("mcps.envvalueplaceholder")}
						aria-label={t("configs.environmentvalue", { count: index + 1 })}
						value={variable.value}
						onChange={(event) =>
							update(index, variable.key, event.target.value)
						}
					/>
					<Button
						variant="ghost"
						size="icon"
						disabled={disabled}
						aria-label={t("configs.removeenvironmentvariable", {
							count: index + 1,
						})}
						onClick={() => onChange(variables.filter((_, i) => i !== index))}
					>
						<X className="size-4" aria-hidden="true" />
					</Button>
				</div>
			))}
			<div className="flex flex-wrap gap-2">
				<Button
					variant="outline"
					size="sm"
					disabled={disabled}
					onClick={() => onChange([...variables, envVar("", "")])}
				>
					{t("configs.addvariable")}
				</Button>
				{variables.length > 0 ? (
					<Toggle
						size="sm"
						className="px-3 text-xs"
						pressed={reveal}
						disabled={disabled}
						onPressedChange={setReveal}
					>
						{reveal ? t("configs.hide") : t("configs.reveal")}
					</Toggle>
				) : null}
			</div>
		</McpFieldRow>
	);
}
