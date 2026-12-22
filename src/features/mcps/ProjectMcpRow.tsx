import { BookPlus, Ellipsis, Pencil, Trash2 } from "lucide-react";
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
import { isDestinationEditable } from "./mcp-validation";

export function ProjectMcpRow({
	entry,
	destinations,
	disabled,
	busy,
	onEdit,
	onPromote,
	onRemove,
	onToggleAll,
}: {
	entry: McpCatalogEntry;
	destinations: McpDestination[];
	disabled: boolean;
	busy: boolean;
	onEdit: () => void;
	onPromote: () => void;
	onRemove: () => void;
	onToggleAll: (enabled: boolean) => void;
}) {
	const { t } = useTranslation();
	const active = destinations.filter((destination) =>
		destination.servers.some(
			(server) => server.name === entry.name && server.enabled,
		),
	).length;
	const all = destinations.length > 0 && active === destinations.length;
	const partial = active > 0 && !all;
	const blocked = destinations.some(
		(destination) => !isDestinationEditable(destination),
	);
	return (
		<li className="space-y-1 px-2 py-3">
			<div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
				<div className="min-w-0 flex-1 basis-32">
					<div className="flex flex-wrap items-center gap-2">
						<Button
							variant="ghost"
							size="sm"
							className="min-w-0 justify-start gap-2 px-0 text-sm font-semibold wrap-anywhere"
							aria-label={t("projects.editmcp", { name: entry.name })}
							disabled={disabled}
							onClick={onEdit}
						>
							{entry.name}
							<Pencil
								className="size-3 text-muted-foreground"
								aria-hidden="true"
							/>
						</Button>
						{entry.locations.length === 0 && (
							<Badge variant="muted">{t("routes.library")}</Badge>
						)}
					</div>
				</div>
				<div className="flex items-center gap-2">
					<span className="text-xs tabular-nums text-muted-foreground">
						{all
							? t("projects.allagents")
							: t("projects.mcpactivations", {
									active,
									total: destinations.length,
								})}
					</span>
					<Switch
						checked={all}
						disabled={disabled || blocked || !destinations.length}
						aria-label={t("projects.mcpgeneraltoggle", { name: entry.name })}
						onCheckedChange={onToggleAll}
					/>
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
								{partial && (
									<DropdownMenuItem
										onSelect={() => onToggleAll(false)}
										disabled={blocked}
									>
										{t("projects.disableall")}
									</DropdownMenuItem>
								)}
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
			</div>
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
