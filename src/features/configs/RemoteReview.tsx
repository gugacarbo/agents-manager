import { useTranslation } from "react-i18next";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
	DiffViewer,
	type EditorLanguage,
} from "@/components/widgets/CodeEditor";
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
	format: EditorLanguage;
	onReread: () => void;
	onSave: () => void;
}) {
	const { t } = useTranslation();
	return (
		<>
			{state === "conflict" && (
				<Alert>
					<AlertDescription className="space-y-2">
						<p>{t("configs.theremotefilechangedreload")}</p>
						<Button variant="outline" onClick={() => onReread()}>
							{t("configs.reloadfromremote")}
						</Button>
					</AlertDescription>
				</Alert>
			)}
			{state === "failed" && (
				<Alert variant="destructive">
					<AlertDescription className="space-y-2">
						<p>{t("configs.savefailedreloadthecurrent")}</p>
						<Button variant="outline" onClick={onReread}>
							{t("configs.reloadfromremote")}
						</Button>
					</AlertDescription>
				</Alert>
			)}
			{state === "unconfirmed" && (
				<Alert>
					<AlertDescription className="space-y-2">
						<p>{t("configs.thesaveresultisunconfirmed")}</p>
						<Button variant="outline" onClick={() => onReread()}>
							{t("configs.verifyremotecontent")}
						</Button>
					</AlertDescription>
				</Alert>
			)}
			{state === "destination-changed" && !notice && (
				<Alert variant="destructive">
					<AlertDescription>
						{t("configs.theremotedestinationchangedopen")}
					</AlertDescription>
				</Alert>
			)}
			{review && (
				<section
					aria-label={t("configs.remotesavereview")}
					className="space-y-2"
				>
					<h3 className="font-medium">{t("configs.reviewremotediff")}</h3>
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
					<Button onClick={() => onSave()}>
						{t("configs.confirmremotesave")}
					</Button>
				</section>
			)}
		</>
	);
}
