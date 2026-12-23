import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ButtonGroup } from "@/components/ui/button-group";
import { Empty, EmptyDescription, EmptyHeader } from "@/components/ui/empty";
import type { SshEnvironment } from "@/lib/ipc/environments";
import type { LibraryItem, SyncSelection } from "@/lib/ipc/library";
import { TARGET_STATUS_KEYS } from "./library-utils";

interface LinkedTargetsProps {
	item: LibraryItem;
	sshEnvs?: SshEnvironment[];
	busy?: boolean;
	onInspect: (selection: SyncSelection[]) => void;
	onUnlink: (path: string, sshEnvId?: string | null) => void;
}

export function LinkedTargets({
	item,
	sshEnvs = [],
	busy = false,
	onInspect,
	onUnlink,
}: LinkedTargetsProps) {
	const { t } = useTranslation();
	return (
		<div className="space-y-2">
			<h3 className="font-medium">{t("library.linkedtargets")}</h3>
			{item.targets.length === 0 ? (
				<Empty className="items-start border-none p-0 text-left md:p-0">
					<EmptyHeader className="items-start text-left">
						<EmptyDescription>
							{t("library.notlinkedtoanytargets")}
						</EmptyDescription>
					</EmptyHeader>
				</Empty>
			) : (
				<ul className="divide-y divide-border">
					{item.targets.map((target) => {
						const envName = target.sshEnvId
							? sshEnvs.find((env) => env.id === target.sshEnvId)?.name
							: undefined;
						return (
							<li
								key={`${target.sshEnvId ?? "local"}:${target.path}`}
								className="flex flex-wrap items-center justify-between gap-2 py-2"
							>
								<div className="flex flex-wrap items-center gap-2 text-sm">
									<span className="break-all">{target.path}</span>
									{target.sshEnvId ? (
										<Badge variant="muted">
											{envName
												? t("library.sshdestination", { name: envName })
												: t("library.ssh")}
										</Badge>
									) : null}
									<Badge
										variant={target.status === "in-sync" ? "success" : "muted"}
									>
										{t(TARGET_STATUS_KEYS[target.status])}
									</Badge>
								</div>
								<ButtonGroup>
									{(target.status === "drifted" ||
										target.status === "outdated" ||
										target.status === "broken-symlink") && (
										<Button
											variant="outline"
											size="sm"
											disabled={busy}
											onClick={() => {
												onInspect([
													{
														agent: target.agent,
														scope: target.scope,
														projectId: target.projectId,
														sshEnvId: target.sshEnvId,
														copy:
															target.strategy === "symlink"
																? false
																: target.strategy === "copy"
																	? true
																	: undefined,
													},
												]);
											}}
										>
											{t("library.inspectrepair")}
										</Button>
									)}
									<Button
										variant="outline"
										size="sm"
										disabled={busy}
										onClick={() => onUnlink(target.path, target.sshEnvId)}
									>
										{t("library.unlink")}
									</Button>
								</ButtonGroup>
							</li>
						);
					})}
				</ul>
			)}
		</div>
	);
}
