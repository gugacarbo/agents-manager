import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Empty, EmptyDescription, EmptyHeader } from "@/components/ui/empty";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import { Toggle } from "@/components/ui/toggle";
import { envVar, type Server } from "@/lib/utils/structured";
import { McpEnvRows } from "./McpEnvRows";

export function McpForm({
	servers,
	agent,
	onChange,
	reveal: revealProp,
	onRevealChange,
}: {
	servers: Server[];
	agent?: string;
	onChange: (servers: Server[]) => void;
	/** Controlled reveal shared with the editor's main toggle; falls
	 * back to local state when the parent does not control it. */
	reveal?: boolean;
	onRevealChange?: (reveal: boolean) => void;
}) {
	const { t } = useTranslation();
	const formId = useId();
	const [localReveal, setLocalReveal] = useState(false);
	const reveal = revealProp ?? localReveal;
	const setReveal = onRevealChange ?? setLocalReveal;
	// Claude Code ignores the flag in this file; its settings deny list rules.
	const togglesHere = agent !== "claude-code";
	function update(index: number, patch: Partial<Server>) {
		onChange(
			servers.map((server, i) =>
				i === index ? { ...server, ...patch } : server,
			),
		);
	}
	return (
		<div className="space-y-4">
			<div className="flex items-center justify-between">
				<h3 className="font-medium">{t("configs.mcpservers")}</h3>
				<Button
					variant="outline"
					size="sm"
					onClick={() =>
						onChange([
							...servers,
							{
								name: "",
								transport: "stdio",
								command: "",
								args: [],
								env: [],
								enabled: true,
							},
						])
					}
				>
					{t("configs.addserver")}
				</Button>
			</div>
			{togglesHere ? null : (
				<FieldDescription className="text-xs">
					{t("configs.claudetogglehint")}
				</FieldDescription>
			)}
			{servers.length === 0 && (
				<Empty className="items-start border-none p-0 text-left md:p-0">
					<EmptyHeader className="items-start text-left">
						<EmptyDescription>
							{t("configs.nomcpserversconfigured")}
						</EmptyDescription>
					</EmptyHeader>
				</Empty>
			)}
			{servers.map((server, index) => {
				const prefix = `${formId}-srv-${index}`;
				return (
					<FieldSet
						// biome-ignore lint/suspicious/noArrayIndexKey: Entries are append-only while editing.
						key={index}
						className="gap-3 rounded-md border border-border p-3"
					>
						<FieldLegend className="mb-0 px-1 text-sm font-normal">
							{t("configs.serverlabel", { count: index + 1 })}
						</FieldLegend>
						<div className="space-y-1.5">
							<Label htmlFor={`${prefix}-name`}>{t("configs.name")}</Label>
							<Input
								id={`${prefix}-name`}
								value={server.name}
								onChange={(event) =>
									update(index, { name: event.target.value })
								}
							/>
							<Button
								variant="outline"
								size="sm"
								onClick={() => onChange(servers.filter((_, i) => i !== index))}
							>
								{t("configs.removeserver")}
							</Button>
						</div>
						<div className="space-y-1.5">
							<Label htmlFor={`${prefix}-transport`}>
								{t("configs.transport")}
							</Label>
							<Select
								value={server.transport}
								onValueChange={(transport) =>
									update(index, {
										transport: transport as Server["transport"],
										...(transport === "http"
											? { command: undefined, args: undefined }
											: { url: undefined }),
									})
								}
							>
								<SelectTrigger id={`${prefix}-transport`} className="w-full">
									<SelectValue />
								</SelectTrigger>
								<SelectContent>
									<SelectItem value="stdio">
										{t("configs.standardinputoutput")}
									</SelectItem>
									<SelectItem value="http">{t("configs.http")}</SelectItem>
								</SelectContent>
							</Select>
						</div>
						{server.transport === "stdio" ? (
							<>
								<div className="space-y-1.5">
									<Label htmlFor={`${prefix}-command`}>
										{t("configs.command")}
									</Label>
									<Input
										id={`${prefix}-command`}
										value={server.command ?? ""}
										onChange={(event) =>
											update(index, { command: event.target.value })
										}
									/>
								</div>
								<div className="space-y-1.5">
									<Label htmlFor={`${prefix}-args`}>
										{t("configs.argumentsoneperline")}
									</Label>
									<Textarea
										id={`${prefix}-args`}
										value={(server.args ?? []).join("\n")}
										onChange={(event) =>
											update(index, {
												args:
													event.target.value === ""
														? []
														: event.target.value.split("\n"),
											})
										}
									/>
								</div>
							</>
						) : (
							<div className="space-y-1.5">
								<Label htmlFor={`${prefix}-url`}>{t("configs.url")}</Label>
								<Input
									id={`${prefix}-url`}
									value={server.url ?? ""}
									onChange={(event) =>
										update(index, { url: event.target.value })
									}
								/>
							</div>
						)}
						{togglesHere ? (
							<div className="flex items-center gap-2">
								<Switch
									id={`${prefix}-enabled`}
									checked={server.enabled}
									onCheckedChange={(checked) =>
										update(index, { enabled: checked })
									}
								/>
								<Label htmlFor={`${prefix}-enabled`} className="font-normal">
									{t("configs.enabled")}
								</Label>
							</div>
						) : null}
						<div className="flex items-center justify-between">
							<span className="text-sm font-medium">
								{t("configs.environment")}
							</span>
							<div className="flex gap-2">
								<Toggle
									variant="outline"
									size="sm"
									pressed={reveal}
									onPressedChange={setReveal}
								>
									{reveal ? t("configs.hide") : t("configs.reveal")}
								</Toggle>
								<Button
									variant="outline"
									size="sm"
									onClick={() =>
										update(index, { env: [...server.env, envVar("", "")] })
									}
								>
									{t("configs.addvariable")}
								</Button>
							</div>
						</div>
						<McpEnvRows
							prefix={prefix}
							server={server}
							reveal={reveal}
							onPatch={(patch) => update(index, patch)}
						/>
						{server.env.some(
							(variable) => variable.value && !variable.isEnvRef,
						) && (
							<FieldDescription className="text-xs">
								{t("configs.considerenvvarreference", {
									example: `${"$"}VAR`,
								})}
							</FieldDescription>
						)}
					</FieldSet>
				);
			})}
		</div>
	);
}
