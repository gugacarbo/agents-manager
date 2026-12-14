import { useEffect, useRef, useState } from "react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Separator } from "@/components/ui/separator";
import { errorCode } from "@/lib/ipc/ipc-errors";
import {
	assertRemoteEntry,
	protectedProjects,
	type RemoteDocument,
	type RemoteEntry,
	type RemoteReview as RemoteReviewData,
	remoteConfigs,
	reviewMatches,
	sameRemoteTarget,
} from "@/lib/ipc/remote-configs";
import { validateConfig } from "@/lib/utils/config-validation";
import { RemoteDraftSection } from "./RemoteDraftSection";
import { RemoteFileList } from "./RemoteFileList";

function errorNextState(err: unknown, fallback: "idle" | "failed") {
	const code = errorCode(err);
	if (code === "ExternalConflict") return "conflict" as const;
	if (code === "RemoteUnconfirmed") return "unconfirmed" as const;
	if (code === "RemoteDestinationChanged")
		return "destination-changed" as const;
	return fallback;
}

export function RemoteConfigEditor({
	environmentId,
	agent,
}: {
	environmentId: string;
	agent: "claude-code" | "codex";
}) {
	const [entries, setEntries] = useState<RemoteEntry[]>([]);
	const [editorSpans, setEditorSpans] = useState<RemoteDocument["secretSpans"]>(
		[],
	);
	const [listing, setListing] = useState(true);
	const [doc, setDoc] = useState<RemoteDocument | null>(null);
	const [draft, setDraft] = useState("");
	const [review, setReview] = useState<RemoteReviewData | null>(null);
	const [reveal, setReveal] = useState(false);
	const [error, setError] = useState("");
	const [state, setState] = useState<
		| "idle"
		| "busy"
		| "conflict"
		| "unconfirmed"
		| "destination-changed"
		| "failed"
	>("idle");
	const [notice, setNotice] = useState("");
	const sequence = useRef(0);
	useEffect(() => {
		const token = ++sequence.current;
		setEntries([]);
		setListing(true);
		setDoc(null);
		remoteConfigs
			.list(environmentId, agent)
			.then((items) => {
				if (token === sequence.current) {
					setEntries(items);
					setListing(false);
				}
			})
			.catch((err) => {
				if (token === sequence.current) {
					setError(remoteConfigs.message(err));
					setListing(false);
				}
			});
		return () => {
			sequence.current++;
		};
	}, [environmentId, agent]);
	async function open(entry: RemoteEntry) {
		const token = ++sequence.current;
		setDoc(null);
		setReview(null);
		setState("busy");
		setError("");
		setNotice("");
		try {
			const current = await remoteConfigs.read(environmentId, entry.id);
			if (token !== sequence.current) return;
			assertRemoteEntry(current, entry, agent);
			setDoc(current);
			setEditorSpans(current.secretSpans);
			setDraft(current.content);
			setState("idle");
		} catch (err) {
			if (token === sequence.current) {
				setError(remoteConfigs.message(err));
				setState("idle");
			}
		}
	}
	async function preview() {
		if (!doc) return;
		const token = ++sequence.current;
		setReview(null);
		setState("busy");
		setError("");
		try {
			const result = await remoteConfigs.review(doc.handle, draft);
			if (token === sequence.current) {
				if (!reviewMatches(result, doc, draft))
					throw "RemoteDestinationChanged";
				setReview(result);
				setState("idle");
			}
		} catch (err) {
			if (token === sequence.current) {
				setError(remoteConfigs.message(err));
				setState(
					errorCode(err) === "ExternalConflict" ||
						errorCode(err) === "RemoteDestinationChanged"
						? errorNextState(err, "idle")
						: "idle",
				);
			}
		}
	}
	async function save() {
		if (!review) return;
		const token = ++sequence.current;
		const reviewId = review.reviewId;
		setReview(null);
		setState("busy");
		setError("");
		try {
			await remoteConfigs.save(reviewId);
			if (token === sequence.current) {
				setNotice("Remote save confirmed. Reopen the file to edit again.");
				setState("destination-changed");
			}
		} catch (err) {
			if (token !== sequence.current) return;
			setState(errorNextState(err, "failed"));
			setError(remoteConfigs.message(err));
		}
	}
	async function reread() {
		if (!doc) return;
		const oldState = state;
		const token = ++sequence.current;
		setState("busy");
		setError("");
		try {
			const current = await remoteConfigs.verify(doc.handle);
			if (token !== sequence.current) return;
			if (!sameRemoteTarget(current, doc) || current.entry.id !== doc.entry.id)
				throw "RemoteDestinationChanged";
			setDoc(current);
			setReview(null);
			setState("idle");
			setNotice(
				oldState === "unconfirmed"
					? current.content === draft
						? "The current remote content matches the draft. The previous save result was not confirmed."
						: "The current remote content differs from the draft. Review again before saving."
					: "Loaded the current remote version; your draft is preserved.",
			);
		} catch (err) {
			if (token === sequence.current) {
				setError(remoteConfigs.message(err));
				setState(
					errorCode(err) === "RemoteDestinationChanged"
						? "destination-changed"
						: oldState,
				);
			}
		}
	}
	const syntax = doc ? validateConfig(draft, doc.entry.format) : null;
	const protectedChange = doc
		? protectedProjects(doc.content, draft, doc.entry)
		: false;
	return (
		<div className="space-y-3">
			<Separator />
			<RemoteFileList
				entries={entries}
				listing={listing}
				busy={state === "busy"}
				onOpen={(entry) => void open(entry)}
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
					onDraftChange={(value) => {
						sequence.current++;
						setDraft(value);
						setReview(null);
						setNotice("");
					}}
					onReread={() => void reread()}
					onSave={() => void save()}
					onPreview={() => void preview()}
				/>
			)}
		</div>
	);
}
