import { Pencil, RefreshCw, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import type { SshEnvironment, SshInventory } from "@/lib/ipc/environments";

interface RemoteInventoryPanelProps {
	selected: SshEnvironment | undefined;
	inventory: SshInventory | null;
	loading: boolean;
	error: string;
	formOpen: boolean;
	onRefresh: () => void;
	onEdit: () => void;
	onRemove: () => void;
}

export function RemoteInventoryPanel({
	selected,
	inventory,
	loading,
	error,
	formOpen,
	onRefresh,
	onEdit,
	onRemove,
}: RemoteInventoryPanelProps) {
	const { t } = useTranslation();
	return (
		<section
			aria-label={t("environments.remoteagentinventory")}
			className="space-y-3 rounded-lg border border-border bg-card p-4"
		>
			<div className="flex flex-wrap justify-between gap-2">
				<div>
					<div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
						<h1 className="text-base font-semibold">
							{selected?.name ?? t("environments.sshenvironment")}
						</h1>
						{inventory && (
							<ul className="flex flex-wrap items-center gap-2">
								{(
									[
										["Claude Code", inventory.claude],
										["Codex", inventory.codex],
									] as const
								).map(([name, found]) => (
									<li key={name} className="flex items-center gap-2 text-sm">
										<Badge
											variant={found ? "success" : "muted"}
											aria-label={t("environments.agentdetectionstatus", {
												name,
												status: found
													? t("agents.detected")
													: t("agents.notdetected"),
											})}
											title={
												found ? t("agents.detected") : t("agents.notdetected")
											}
										>
											{name}
										</Badge>
									</li>
								))}
							</ul>
						)}
					</div>
					{inventory && (
						<p className="mt-1 font-mono text-xs text-muted-foreground wrap-anywhere">
							{inventory.user}@{inventory.host}:{inventory.port}
						</p>
					)}
				</div>
				<div className="flex flex-wrap items-center gap-2">
					<Button
						variant="outline"
						size="icon-sm"
						aria-label={t("environments.refreshinventory")}
						title={t("environments.refreshinventory")}
						disabled={loading || formOpen}
						onClick={onRefresh}
					>
						<RefreshCw aria-hidden="true" />
					</Button>
					<Button
						variant="outline"
						size="icon-sm"
						aria-label={t("environments.editenvironment")}
						title={t("environments.editenvironment")}
						onClick={onEdit}
					>
						<Pencil aria-hidden="true" />
					</Button>
					<Button
						variant="outline"
						size="icon-sm"
						aria-label={t("environments.removeenvironment")}
						title={t("environments.removeenvironment")}
						onClick={onRemove}
					>
						<Trash2 aria-hidden="true" />
					</Button>
				</div>
			</div>

			{loading && (
				<p role="status" className="flex items-center gap-2 text-sm">
					<Spinner aria-hidden="true" />
					{t("environments.checkingremoteagentinventory")}
				</p>
			)}
			{error && (
				<Alert variant="destructive">
					<AlertDescription>{error}</AlertDescription>
				</Alert>
			)}
		</section>
	);
}
