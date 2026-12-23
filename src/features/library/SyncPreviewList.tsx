import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent } from "@/components/ui/card";
import { Toggle } from "@/components/ui/toggle";
import { DiffViewer } from "@/components/widgets/CodeEditor";
import type { SshEnvironment } from "@/lib/ipc/environments";
import type { SyncPreview } from "@/lib/ipc/library";
import { maskedConfig } from "@/lib/utils/editor-secrets";

interface SyncPreviewListProps {
	items: SyncPreview[];
	sshEnvs?: SshEnvironment[];
}

export function SyncPreviewList({ items, sshEnvs = [] }: SyncPreviewListProps) {
	const { t } = useTranslation();
	const [reveal, setReveal] = useState(false);
	return (
		<section aria-label={t("library.syncpreview")} className="space-y-3">
			<div className="flex items-center justify-between">
				<h3 className="font-medium">{t("library.previewsync")}</h3>
				<Toggle
					variant="outline"
					size="sm"
					pressed={reveal}
					onPressedChange={setReveal}
				>
					{reveal ? t("patterns.hidesecrets") : t("patterns.revealsecrets")}
				</Toggle>
			</div>
			{items.map((item) => {
				const envName = item.sshEnvId
					? (sshEnvs.find((env) => env.id === item.sshEnvId)?.name ??
						item.sshEnvId)
					: null;
				return (
					<Card
						key={`${item.sshEnvId ?? "local"}:${item.agent}:${item.targetPath}`}
						className="rounded-md"
					>
						<CardContent className="space-y-2 p-3">
							<div className="flex flex-wrap items-center gap-2">
								<p className="text-sm font-medium wrap-anywhere">
									{envName
										? `${t("library.sshpreviewprefix", { name: envName })} · `
										: ""}
									{item.agent} · {item.scope} · {item.targetPath}
								</p>
								<Badge variant={item.changed ? "default" : "muted"}>
									{item.changed
										? t("library.changespending")
										: t("library.nochanges")}
								</Badge>
							</div>
							<p className="text-xs text-muted-foreground">
								{t("library.syncpreviewdetails", {
									strategy: item.strategy,
									sha256: item.expectedSha256 ?? t("library.absent"),
								})}
							</p>
							{(item.skillAuxFiles ?? []).length > 0 ? (
								<ul className="space-y-1 text-xs">
									{(item.skillAuxFiles ?? []).map((aux) => (
										<li key={aux.relativePath} className="flex flex-wrap gap-2">
											<span className="font-medium wrap-anywhere">
												{aux.relativePath}
											</span>
											<span className="text-muted-foreground">
												{aux.currentSha256 === null
													? t("library.new")
													: aux.proposedSha256 === null
														? t("library.removed")
														: aux.changed
															? t("library.changed")
															: t("library.unchanged")}
											</span>
											{aux.hasLiteralSecrets ? (
												<Badge className="bg-destructive/15 text-destructive ring-destructive/30">
													{t("library.containssecrets")}
												</Badge>
											) : null}
										</li>
									))}
								</ul>
							) : null}
							{item.warnings.map((warning) => (
								<Alert key={warning} variant="destructive">
									<AlertDescription>{warning}</AlertDescription>
								</Alert>
							))}
							<DiffViewer
								original={
									reveal
										? (item.currentContent ?? "")
										: maskedConfig(
												item.currentContent ?? "",
												item.currentSecretSpans,
											)
								}
								modified={
									reveal
										? item.proposedContent
										: maskedConfig(
												item.proposedContent,
												item.proposedSecretSpans,
											)
								}
								language="markdown"
							/>
						</CardContent>
					</Card>
				);
			})}
		</section>
	);
}
