import { useState } from "react";
import { DiffViewer } from "@/components/CodeEditor";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent } from "@/components/ui/card";
import { Toggle } from "@/components/ui/toggle";
import { maskedConfig } from "@/lib/editor-secrets";
import type { SshEnvironment } from "@/lib/environments";
import type { SyncPreview } from "@/lib/library";

interface SyncPreviewListProps {
	items: SyncPreview[];
	sshEnvs?: SshEnvironment[];
}

export function SyncPreviewList({ items, sshEnvs = [] }: SyncPreviewListProps) {
	const [reveal, setReveal] = useState(false);
	return (
		<section aria-label="Sync preview" className="space-y-3">
			<div className="flex items-center justify-between">
				<h3 className="font-medium">Preview sync</h3>
				<Toggle
					variant="outline"
					size="sm"
					pressed={reveal}
					onPressedChange={setReveal}
				>
					{reveal ? "Hide secrets" : "Reveal secrets"}
				</Toggle>
			</div>
			{items.map((item) => {
				const envName = item.sshEnvId
					? (sshEnvs.find((env) => env.id === item.sshEnvId)?.name ??
						item.sshEnvId)
					: null;
				return (
					<Card
						key={`${item.sshEnvId ?? "local"}:${item.targetPath}`}
						className="rounded-md"
					>
						<CardContent className="space-y-2 p-3">
							<div className="flex flex-wrap items-center gap-2">
								<p className="text-sm font-medium wrap-anywhere">
									{envName ? `SSH (${envName}) · ` : ""}
									{item.agent} · {item.scope} · {item.targetPath}
								</p>
								<Badge variant={item.changed ? "default" : "muted"}>
									{item.changed ? "Changes pending" : "No changes"}
								</Badge>
							</div>
							<p className="text-xs text-muted-foreground">
								Strategy: {item.strategy} · Expected SHA-256:{" "}
								{item.expectedSha256 ?? "absent"}
							</p>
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
