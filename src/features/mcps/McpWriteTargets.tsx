import { useTranslation } from "react-i18next";
import { Switch } from "@/components/ui/switch";
import type { McpDestination } from "./mcp-data";
import { shortPath, type WriteStatus } from "./mcp-validation";

interface McpWriteTargetsProps {
	targets: Array<{
		destination: McpDestination;
		status: WriteStatus;
		enabled: boolean;
	}>;
	disabled: boolean;
	onEnabledChange: (destinationId: string, enabled: boolean) => void;
}

/** Enabling a denied Claude Code server only touches its settings file. */
function changedPath(destination: McpDestination, status: WriteStatus): string {
	return status === "enable" || status === "disable"
		? (destination.denyFile?.path ?? destination.path)
		: destination.path;
}

/** One row per agent: its file, what a save does to it, and its switch. */
export function McpWriteTargets({
	targets,
	disabled,
	onEnabledChange,
}: McpWriteTargetsProps) {
	const { t } = useTranslation();
	if (targets.length === 0) return null;
	// One blocked file blocks the whole save, so no other file will change.
	const saveBlocked = targets.some(({ status }) => status === "blocked");
	const statusLabels: Record<WriteStatus, string> = {
		present: "",
		absent: "",
		replace: saveBlocked ? "" : t("mcps.willreplace"),
		add: saveBlocked ? "" : t("mcps.willadd"),
		enable: saveBlocked ? "" : t("mcps.willenable"),
		disable: saveBlocked ? "" : t("mcps.willdisable"),
		remove: saveBlocked ? "" : t("mcps.willremove"),
		blocked: t("mcps.blockedtitle"),
	};
	return (
		<ul aria-label={t("mcps.writetitle")} className="space-y-1.5 text-xs">
			{targets.map(({ destination, status, enabled }) => {
				const path = changedPath(destination, status);
				return (
					<li
						key={destination.id}
						className="flex flex-wrap items-center gap-x-4"
					>
						<span className="w-full shrink-0 text-muted-foreground sm:w-24">
							{destination.agentName}
						</span>
						<code
							title={path}
							className="min-w-0 flex-1 font-mono text-muted-foreground wrap-anywhere"
						>
							{shortPath(path)}
						</code>
						<span className="font-medium">{statusLabels[status]}</span>
						<Switch
							size="sm"
							aria-label={t("mcps.enabledin", { agent: destination.agentName })}
							checked={enabled}
							disabled={disabled}
							onCheckedChange={(checked) =>
								onEnabledChange(destination.id, checked)
							}
						/>
					</li>
				);
			})}
		</ul>
	);
}
