import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Toggle } from "@/components/ui/toggle";
import { CodeEditor } from "@/components/widgets/CodeEditor";
import type {
	RemoteDocument,
	RemoteReview as RemoteReviewData,
} from "@/lib/ipc/remote-configs";
import { RemoteReview } from "./RemoteReview";

interface RemoteDraftSectionProps {
	doc: RemoteDocument;
	draft: string;
	editorSpans: RemoteDocument["secretSpans"];
	reveal: boolean;
	state: string;
	notice: string;
	review: RemoteReviewData | null;
	syntax: string | null;
	protectedChange: boolean;
	onRevealChange: (reveal: boolean) => void;
	onDraftChange: (value: string) => void;
	onReread: () => void;
	onSave: () => void;
	onPreview: () => void;
}

export function RemoteDraftSection({
	doc,
	draft,
	editorSpans,
	reveal,
	state,
	notice,
	review,
	syntax,
	protectedChange,
	onRevealChange,
	onDraftChange,
	onReread,
	onSave,
	onPreview,
}: RemoteDraftSectionProps) {
	return (
		<>
			<p className="font-mono text-sm wrap-anywhere">
				{doc.user}@{doc.host}:{doc.port} · {doc.path}
			</p>
			<Toggle
				variant="outline"
				pressed={reveal}
				onPressedChange={onRevealChange}
			>
				{reveal ? "Hide secrets" : "Reveal secrets"}
			</Toggle>
			<CodeEditor
				ariaLabel="Remote configuration editor"
				value={draft}
				language={doc.entry.format}
				secretSpans={editorSpans}
				revealSecrets={reveal}
				readOnly={
					state === "busy" ||
					state === "unconfirmed" ||
					state === "destination-changed"
				}
				onChange={onDraftChange}
			/>
			{syntax && (
				<Alert variant="destructive">
					<AlertDescription>
						Invalid {doc.entry.format}: {syntax}
					</AlertDescription>
				</Alert>
			)}
			{protectedChange && (
				<Alert variant="destructive">
					<AlertDescription>
						Project settings in this shared file cannot be changed remotely.
					</AlertDescription>
				</Alert>
			)}
			<RemoteReview
				state={state}
				notice={notice}
				review={review}
				reveal={reveal}
				format={doc.entry.format}
				onReread={onReread}
				onSave={onSave}
			/>
			<Button
				variant="outline"
				disabled={
					state !== "idle" ||
					!!syntax ||
					protectedChange ||
					draft === doc.content
				}
				onClick={onPreview}
			>
				Review remote diff
			</Button>
		</>
	);
}
