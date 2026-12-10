import { useId, useState } from "react";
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

export function McpForm({
	servers,
	existingNames = [],
	onChange,
}: {
	servers: Server[];
	existingNames?: string[];
	onChange: (servers: Server[]) => void;
}) {
	const formId = useId();
	const [reveal, setReveal] = useState(false);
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
				<h3 className="font-medium">MCP servers</h3>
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
					Add server
				</Button>
			</div>
			{servers.length === 0 && (
				<Empty className="items-start border-none p-0 text-left md:p-0">
					<EmptyHeader className="items-start text-left">
						<EmptyDescription>No MCP servers configured.</EmptyDescription>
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
							Server {index + 1}
						</FieldLegend>
						<div className="space-y-1.5">
							<Label htmlFor={`${prefix}-name`}>Name</Label>
							<Input
								id={`${prefix}-name`}
								value={server.name}
								readOnly={existingNames.includes(server.name)}
								onChange={(event) =>
									update(index, { name: event.target.value })
								}
							/>
						</div>
						<div className="space-y-1.5">
							<Label htmlFor={`${prefix}-transport`}>Transport</Label>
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
									<SelectItem value="stdio">Standard input/output</SelectItem>
									<SelectItem value="http">HTTP</SelectItem>
								</SelectContent>
							</Select>
						</div>
						{server.transport === "stdio" ? (
							<>
								<div className="space-y-1.5">
									<Label htmlFor={`${prefix}-command`}>Command</Label>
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
										Arguments (one per line)
									</Label>
									<Textarea
										id={`${prefix}-args`}
										value={(server.args ?? []).join("\n")}
										onChange={(event) =>
											update(index, { args: event.target.value.split("\n") })
										}
									/>
								</div>
							</>
						) : (
							<div className="space-y-1.5">
								<Label htmlFor={`${prefix}-url`}>URL</Label>
								<Input
									id={`${prefix}-url`}
									value={server.url ?? ""}
									onChange={(event) =>
										update(index, { url: event.target.value })
									}
								/>
							</div>
						)}
						<div className="flex items-center gap-2">
							<Switch
								id={`${prefix}-enabled`}
								checked={server.enabled}
								onCheckedChange={(checked) =>
									update(index, { enabled: checked })
								}
							/>
							<Label htmlFor={`${prefix}-enabled`} className="font-normal">
								Enabled
							</Label>
						</div>
						<div className="flex items-center justify-between">
							<span className="text-sm font-medium">Environment</span>
							<div className="flex gap-2">
								<Toggle
									variant="outline"
									size="sm"
									pressed={reveal}
									onPressedChange={setReveal}
								>
									{reveal ? "Hide" : "Reveal"}
								</Toggle>
								<Button
									variant="outline"
									size="sm"
									onClick={() =>
										update(index, { env: [...server.env, envVar("", "")] })
									}
								>
									Add variable
								</Button>
							</div>
						</div>
						{server.env.map((variable, envIndex) => (
							<div
								// biome-ignore lint/suspicious/noArrayIndexKey: Entries are append-only while editing.
								key={envIndex}
								className="grid gap-2 sm:grid-cols-2"
							>
								<div className="space-y-1.5">
									<Label htmlFor={`${prefix}-key-${envIndex}`}>Key</Label>
									<Input
										id={`${prefix}-key-${envIndex}`}
										aria-label={`Environment key ${envIndex + 1}`}
										value={variable.key}
										onChange={(event) =>
											update(index, {
												env: server.env.map((item, i) =>
													i === envIndex
														? envVar(event.target.value, item.value)
														: item,
												),
											})
										}
									/>
								</div>
								<div className="space-y-1.5">
									<Label htmlFor={`${prefix}-val-${envIndex}`}>Value</Label>
									<Input
										id={`${prefix}-val-${envIndex}`}
										aria-label={`Environment value ${envIndex + 1}`}
										type={reveal ? "text" : "password"}
										value={variable.value}
										onChange={(event) =>
											update(index, {
												env: server.env.map((item, i) =>
													i === envIndex
														? envVar(item.key, event.target.value)
														: item,
												),
											})
										}
									/>
								</div>
							</div>
						))}
						{server.env.some(
							(variable) => variable.value && !variable.isEnvRef,
						) && (
							<FieldDescription className="text-xs">
								Consider an environment variable reference such as {`\${VAR}`}{" "}
								instead of a literal value.
							</FieldDescription>
						)}
					</FieldSet>
				);
			})}
		</div>
	);
}
