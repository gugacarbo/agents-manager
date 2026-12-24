import { useId } from "react";
import { useTranslation } from "react-i18next";
import { FieldDescription, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import type { Server } from "@/lib/utils/structured";
import { McpEnvFields } from "./McpEnvFields";
import { McpFieldRow } from "./McpFieldRow";
import type { ServerFieldErrors } from "./mcp-validation";

interface McpServerFieldsProps {
	value: Server;
	errors: ServerFieldErrors;
	disabled?: boolean;
	/** Hide env fields when targeting only Codex HTTP servers, or warn when Codex is one of the targets. */
	codexHttpEnv?: "none" | "hide" | "warn";
	onChange: (next: Server) => void;
}

export function McpServerFields({
	value,
	errors,
	disabled = false,
	codexHttpEnv = "none",
	onChange,
}: McpServerFieldsProps) {
	const { t } = useTranslation();
	const fields = `${useId()}-server`;

	function update(patch: Partial<Server>) {
		onChange({ ...value, ...patch });
	}

	function control(name: "name" | "command" | "args" | "url") {
		return {
			id: `${fields}-${name}`,
			"aria-invalid": errors[name] ? true : undefined,
			"aria-describedby": errors[name] ? `${fields}-${name}-error` : undefined,
		};
	}

	function row(name: "name" | "command" | "args" | "url") {
		return {
			htmlFor: `${fields}-${name}`,
			error: errors[name],
			errorId: `${fields}-${name}-error`,
		};
	}

	return (
		<FieldSet disabled={disabled} className="gap-3">
			<McpFieldRow label={t("configs.name")} {...row("name")}>
				<Input
					{...control("name")}
					value={value.name}
					onChange={(event) => update({ name: event.target.value })}
				/>
			</McpFieldRow>
			<McpFieldRow
				label={t("configs.transport")}
				htmlFor={`${fields}-transport`}
			>
				<Select
					value={value.transport}
					onValueChange={(transport) => {
						update(
							transport === "http"
								? {
										transport: "http",
										command: undefined,
										args: undefined,
										url: value.url ?? "",
										...(codexHttpEnv === "hide" ? { env: [] } : {}),
									}
								: {
										transport: "stdio",
										url: undefined,
										command: value.command ?? "",
										args: value.args ?? [],
									},
						);
					}}
				>
					<SelectTrigger id={`${fields}-transport`} className="w-full">
						<SelectValue />
					</SelectTrigger>
					<SelectContent>
						<SelectItem value="stdio">
							{t("configs.standardinputoutput")}
						</SelectItem>
						<SelectItem value="http">{t("configs.http")}</SelectItem>
					</SelectContent>
				</Select>
			</McpFieldRow>
			{value.transport === "stdio" ? (
				<>
					<McpFieldRow label={t("configs.command")} {...row("command")}>
						<Input
							{...control("command")}
							className="font-mono"
							value={value.command ?? ""}
							onChange={(event) => update({ command: event.target.value })}
						/>
					</McpFieldRow>
					<McpFieldRow label={t("mcps.arguments")} {...row("args")}>
						<Textarea
							{...control("args")}
							className="font-mono"
							placeholder={t("mcps.argumentsplaceholder")}
							value={(value.args ?? []).join("\n")}
							onChange={(event) =>
								update({
									args:
										event.target.value === ""
											? []
											: event.target.value.split("\n"),
								})
							}
						/>
					</McpFieldRow>
				</>
			) : (
				<McpFieldRow label={t("configs.url")} {...row("url")}>
					<Input
						{...control("url")}
						className="font-mono"
						value={value.url ?? ""}
						onChange={(event) => update({ url: event.target.value })}
					/>
				</McpFieldRow>
			)}
			{value.transport === "http" && codexHttpEnv === "hide" ? (
				<FieldDescription className="text-xs">
					{t("configs.codexhttpenvhint")}
				</FieldDescription>
			) : (
				<>
					<McpEnvFields
						variables={value.env}
						error={errors.env}
						disabled={disabled}
						onChange={(env) => update({ env })}
					/>
					{value.transport === "http" && codexHttpEnv === "warn" ? (
						<FieldDescription className="text-xs">
							{t("configs.codexhttpenvignored")}
						</FieldDescription>
					) : null}
				</>
			)}
		</FieldSet>
	);
}
