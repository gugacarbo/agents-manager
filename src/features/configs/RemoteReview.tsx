import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { DiffViewer } from "@/components/widgets/CodeEditor";
import type { RemoteReview as RemoteReviewData } from "@/lib/ipc/remote-configs";
import { maskedConfig } from "@/lib/utils/editor-secrets";
export function RemoteReview({
	state,
	notice,
	review,
	reveal,
	format,
	onReread,
	onSave,
}: {
	state: string;
	notice: string;
	review: RemoteReviewData | null;
	reveal: boolean;
	format: "json" | "toml";
	onReread: () => void;
	onSave: () => void;
}) {
	return (
		<>
			{state === "conflict" && (
				<Alert>
					<AlertDescription className="space-y-2">
						<p>
							The remote file changed. Reload the current version; your draft
							will be preserved.
						</p>
						<Button variant="outline" onClick={() => onReread()}>
							Reload from remote
						</Button>
					</AlertDescription>
				</Alert>
			)}
			{state === "failed" && (
				<Alert variant="destructive">
					<AlertDescription className="space-y-2">
						<p>
							Save failed. Reload the current remote version before reviewing
							again; your draft will be preserved.
						</p>
						<Button variant="outline" onClick={onReread}>
							Reload from remote
						</Button>
					</AlertDescription>
				</Alert>
			)}
			{state === "unconfirmed" && (
				<Alert>
					<AlertDescription className="space-y-2">
						<p>
							The save result is unconfirmed. Verify the current remote content
							before taking further action; no retry has been made.
						</p>
						<Button variant="outline" onClick={() => onReread()}>
							Verify remote content
						</Button>
					</AlertDescription>
				</Alert>
			)}
			{state === "destination-changed" && !notice && (
				<Alert variant="destructive">
					<AlertDescription>
						The remote destination changed. Open the file again before editing.
					</AlertDescription>
				</Alert>
			)}
			{review && (
				<section aria-label="Remote save review" className="space-y-2">
					<h3 className="font-medium">Review remote diff</h3>
					<p className="font-mono text-sm wrap-anywhere">
						{review.user}@{review.host}:{review.port} · {review.path}
					</p>
					<DiffViewer
						language={format}
						original={
							reveal
								? review.originalContent
								: maskedConfig(
										review.originalContent,
										review.originalSecretSpans,
									)
						}
						modified={
							reveal
								? review.proposedContent
								: maskedConfig(
										review.proposedContent,
										review.proposedSecretSpans,
									)
						}
					/>
					<Button onClick={() => onSave()}>Confirm remote save</Button>
				</section>
			)}
		</>
	);
}
