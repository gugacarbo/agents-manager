import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Switch } from "@/components/ui/switch";
import type { McpDestination } from "./mcp-data";
import { isDestinationEditable, supportsNativeDisable } from "./mcp-validation";

export function ProjectMcpAgentControls({
	name,
	destinations,
	disabled,
	onToggle,
}: {
	name: string;
	destinations: McpDestination[];
	disabled: boolean;
	onToggle: (destination: McpDestination, enabled: boolean) => void;
}) {
	const { t } = useTranslation();
	const descriptionId = useId();
	const [focused, setFocused] = useState<string | null>(null);
	const descriptions = destinations.map((destination) => {
		const server = destination.servers.find((item) => item.name === name);
		const key = !server
			? "projects.mcpnotconfigured"
			: !server.enabled
				? "projects.mcpdisabled"
				: supportsNativeDisable(destination)
					? "projects.mcpactive"
					: "projects.mcpoffremove";
		return {
			destination,
			text: t(key, {
				name,
				agent: destination.agentName,
				path: destination.path,
				settings: destination.denyFile?.path ?? destination.path,
			}),
		};
	});
	return (
		<div className="space-y-2">
			<ul className="space-y-2">
				{descriptions.map(({ destination, text }, index) => {
					const enabled = destination.servers.some(
						(server) => server.name === name && server.enabled,
					);
					const id = `${descriptionId}-${index}`;
					return (
						<li
							key={destination.id}
							className="flex items-center justify-between gap-3 text-xs text-muted-foreground"
						>
							<span>{destination.agentName}</span>
							<Switch
								checked={enabled}
								disabled={disabled || !isDestinationEditable(destination)}
								aria-label={t("projects.mcpagenttoggle", {
									name,
									agent: destination.agentName,
								})}
								aria-describedby={id}
								onFocus={() => setFocused(destination.id)}
								onBlur={() => setFocused(null)}
								onCheckedChange={(checked) => onToggle(destination, checked)}
							/>
							<span id={id} className="sr-only">
								{text}
							</span>
						</li>
					);
				})}
			</ul>
			{focused && (
				<p className="text-xs text-muted-foreground wrap-anywhere">
					{
						descriptions.find(({ destination }) => destination.id === focused)
							?.text
					}
				</p>
			)}
		</div>
	);
}
