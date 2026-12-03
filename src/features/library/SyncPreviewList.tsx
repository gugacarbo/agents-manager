import { useState } from "react";
import { DiffViewer } from "@/components/CodeEditor";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent } from "@/components/ui/card";
import { Toggle } from "@/components/ui/toggle";
import { maskedConfig } from "@/lib/editor-secrets";
import type { SyncPreview } from "@/lib/library";
export function SyncPreviewList({ items }: { items: SyncPreview[] }) {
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
			{items.map((item) => (
				<Card key={item.targetPath} className="rounded-md">
					<CardContent className="space-y-2 p-3">
						<div className="flex flex-wrap items-center gap-2">
							<p className="text-sm font-medium wrap-anywhere">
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
									: maskedConfig(item.proposedContent, item.proposedSecretSpans)
							}
							language="markdown"
						/>
					</CardContent>
				</Card>
			))}
		</section>
	);
}
