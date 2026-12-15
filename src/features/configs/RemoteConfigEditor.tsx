import { Alert, AlertDescription } from "@/components/ui/alert";
import { Separator } from "@/components/ui/separator";
import { RemoteDraftSection } from "./RemoteDraftSection";
import { RemoteFileList } from "./RemoteFileList";
import { useRemoteConfigEditor } from "./use-remote-config-editor";

export function RemoteConfigEditor({
	environmentId,
	agent,
}: {
	environmentId: string;
	agent: "claude-code" | "codex";
}) {
	const {
		entries,
		listing,
		doc,
		draft,
		editorSpans,
		reveal,
		setReveal,
		state,
		notice,
		error,
		review,
		syntax,
		protectedChange,
		open,
		preview,
		save,
		reread,
		handleDraftChange,
	} = useRemoteConfigEditor(environmentId, agent);

	return (
		<div className="space-y-3">
			<Separator />
			<RemoteFileList
				entries={entries}
				listing={listing}
				busy={state === "busy"}
				onOpen={open}
			/>
			{error && (
				<Alert variant="destructive">
					<AlertDescription>{error}</AlertDescription>
				</Alert>
			)}
			{notice && <p role="status">{notice}</p>}
			{doc && (
				<RemoteDraftSection
					doc={doc}
					draft={draft}
					editorSpans={editorSpans}
					reveal={reveal}
					state={state}
					notice={notice}
					review={review}
					syntax={syntax}
					protectedChange={protectedChange}
					onRevealChange={setReveal}
					onDraftChange={handleDraftChange}
					onReread={reread}
					onSave={save}
					onPreview={preview}
				/>
			)}
		</div>
	);
}
