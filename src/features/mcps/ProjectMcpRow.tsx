// cspell:ignore mcpnotconfigured mcpdisabled mcpactive mcpoffremove
import { BookPlus, Ellipsis, Pencil, Trash2 } from "lucide-react";
import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Switch } from "@/components/ui/switch";
import type { McpCatalogEntry, McpDestination } from "./mcp-data";
import { isDestinationEditable, supportsNativeDisable } from "./mcp-validation";

export function ProjectMcpRow({
	entry,
	destinations,
	disabled,
	busy,
	onEdit,
	onPromote,
	onRemove,
	onToggle,
}: {
	entry: McpCatalogEntry;
	destinations: McpDestination[];
	disabled: boolean;
	busy: boolean;
	onEdit: () => void;
	onPromote: () => void;
	onRemove: () => void;
	onToggle: (destination: McpDestination, enabled: boolean) => void;
}) {
	const { t } = useTranslation();
	const descriptionId = useId();
	const [focused, setFocused] = useState<string | null>(null);
	const descriptions = destinations.map((destination) => {
		const server = destination.servers.find((item) => item.name === entry.name);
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
				name: entry.name,
				agent: destination.agentName,
				path: destination.path,
				settings: destination.denyFile?.path ?? destination.path,
			}),
		};
	});
	return (
		<li className="space-y-2 px-2 py-3">
			<div className="flex items-center gap-2">
				<Button
					variant="ghost"
					className="min-w-0 flex-1 justify-start gap-2 px-0 text-sm font-medium wrap-anywhere"
					aria-label={t("projects.editmcp", { name: entry.name })}
					disabled={disabled}
					onClick={onEdit}
				>
					{entry.name}
					<Pencil className="size-3 text-muted-foreground" aria-hidden="true" />
				</Button>
				{entry.locations.length === 0 && (
					<Badge variant="muted">{t("routes.library")}</Badge>
				)}
				{entry.locations.length > 0 && (
					<DropdownMenu>
						<DropdownMenuTrigger asChild>
							<Button
								variant="ghost"
								size="icon-sm"
								disabled={disabled}
								aria-label={t("projects.mcpactions", { name: entry.name })}
							>
								<Ellipsis aria-hidden="true" />
							</Button>
						</DropdownMenuTrigger>
						<DropdownMenuContent align="end">
							<DropdownMenuItem onSelect={onPromote}>
								<BookPlus aria-hidden="true" />
								{t("projects.savemcp", { name: entry.name })}
							</DropdownMenuItem>
							<DropdownMenuItem
								onSelect={onRemove}
								className="text-destructive"
							>
								<Trash2 aria-hidden="true" />
								{t("projects.removemcp", { name: entry.name })}
							</DropdownMenuItem>
						</DropdownMenuContent>
					</DropdownMenu>
				)}
			</div>
			<div className="grid grid-cols-1 gap-x-3 gap-y-2 @xs:grid-cols-3">
				{descriptions.map(({ destination, text }, index) => {
					const enabled = destination.servers.some(
						(server) => server.name === entry.name && server.enabled,
					);
					const id = `${descriptionId}-${index}`;
					return (
						<div
							key={destination.id}
							className="flex min-w-0 items-center justify-between gap-1.5 text-xs text-muted-foreground @xs:flex-col @xs:items-start @md:items-center"
						>
							<span className="@md:sr-only">{destination.agentName}</span>
							<Switch
								checked={enabled}
								disabled={disabled || !isDestinationEditable(destination)}
								aria-label={t("projects.mcpagenttoggle", {
									name: entry.name,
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
						</div>
					);
				})}
			</div>
			{focused && (
				<p className="text-xs text-muted-foreground wrap-anywhere">
					{
						descriptions.find(({ destination }) => destination.id === focused)
							?.text
					}
				</p>
			)}
			{busy && (
				<p role="status" className="text-xs text-muted-foreground">
					{t("mcps.saving")}
				</p>
			)}
			{destinations
				.filter((destination) => !isDestinationEditable(destination))
				.map((destination) => (
					<p
						key={destination.id}
						className="text-xs text-muted-foreground wrap-anywhere"
					>
						{t("projects.mcpblocked", {
							agent: destination.agentName,
							path: destination.path,
						})}
						{destination.error && (
							<span className="block">{destination.error}</span>
						)}
						{destination.unsupported.length > 0 && (
							<span className="block">
								{destination.unsupported.join(", ")}
							</span>
						)}
					</p>
				))}
		</li>
	);
}
