import { useMutation, useQuery } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { errorCode } from "@/lib/ipc/ipc-errors";
import {
	assertRemoteEntry,
	protectedProjects,
	type RemoteDocument,
	type RemoteEntry,
	type RemoteReview as RemoteReviewData,
	remoteConfigs,
	remoteConfigsListQueryKey,
	reviewMatches,
	sameRemoteTarget,
} from "@/lib/ipc/remote-configs";
import { validateConfig } from "@/lib/utils/config-validation";

type RemoteEditorState =
	| "idle"
	| "busy"
	| "conflict"
	| "unconfirmed"
	| "destination-changed"
	| "failed";

function errorNextState(err: unknown, fallback: "idle" | "failed") {
	const code = errorCode(err);
	if (code === "ExternalConflict") return "conflict" as const;
	if (code === "RemoteUnconfirmed") return "unconfirmed" as const;
	if (code === "RemoteDestinationChanged")
		return "destination-changed" as const;
	return fallback;
}

export function useRemoteConfigEditor(
	environmentId: string,
	agent: "claude-code" | "codex",
) {
	const [editorSpans, setEditorSpans] = useState<RemoteDocument["secretSpans"]>(
		[],
	);
	const [doc, setDoc] = useState<RemoteDocument | null>(null);
	const [draft, setDraft] = useState("");
	const [review, setReview] = useState<RemoteReviewData | null>(null);
	const [reveal, setReveal] = useState(false);
	const [actionError, setActionError] = useState("");
	const [state, setState] = useState<RemoteEditorState>("idle");
	const [notice, setNotice] = useState("");
	const sequence = useRef(0);
	const scopeKey = `${environmentId}:${agent}`;
	const scopeRef = useRef(scopeKey);

	useEffect(() => {
		scopeRef.current = scopeKey;
		sequence.current++;
		setDoc(null);
		setReview(null);
		setActionError("");
		setNotice("");
		setState("idle");
		setDraft("");
		setEditorSpans([]);
		setReveal(false);
		return () => {
			sequence.current++;
		};
	}, [scopeKey]);

	const listQuery = useQuery({
		queryKey: remoteConfigsListQueryKey(environmentId, agent),
		queryFn: () => remoteConfigs.list(environmentId, agent),
		staleTime: 30_000,
	});

	const readMutation = useMutation({
		mutationFn: async ({
			envId,
			entry,
			expectedAgent,
		}: {
			envId: string;
			entry: RemoteEntry;
			expectedAgent: "claude-code" | "codex";
			token: number;
		}) => {
			const current = await remoteConfigs.read(envId, entry.id);
			assertRemoteEntry(current, entry, expectedAgent);
			return current;
		},
		onSuccess: (current, { token }) => {
			if (token !== sequence.current) return;
			setDoc(current);
			setEditorSpans(current.secretSpans);
			setDraft(current.content);
			setState("idle");
		},
		onError: (err, { token }) => {
			if (token !== sequence.current) return;
			setActionError(remoteConfigs.message(err));
			setState("idle");
		},
	});

	const reviewMutation = useMutation({
		mutationFn: async ({
			currentDoc,
			draftContent,
		}: {
			currentDoc: RemoteDocument;
			draftContent: string;
			token: number;
		}) => {
			const result = await remoteConfigs.review(
				currentDoc.handle,
				draftContent,
			);
			if (!reviewMatches(result, currentDoc, draftContent)) {
				throw "RemoteDestinationChanged";
			}
			return result;
		},
		onSuccess: (result, { token }) => {
			if (token !== sequence.current) return;
			setReview(result);
			setState("idle");
		},
		onError: (err, { token }) => {
			if (token !== sequence.current) return;
			setActionError(remoteConfigs.message(err));
			setState(
				errorCode(err) === "ExternalConflict" ||
					errorCode(err) === "RemoteDestinationChanged"
					? errorNextState(err, "idle")
					: "idle",
			);
		},
	});

	const saveMutation = useMutation({
		mutationFn: ({ reviewId }: { reviewId: string; token: number }) =>
			remoteConfigs.save(reviewId),
		onSuccess: (_result, { token }) => {
			if (token !== sequence.current) return;
			setNotice("Remote save confirmed. Reopen the file to edit again.");
			setState("destination-changed");
		},
		onError: (err, { token }) => {
			if (token !== sequence.current) return;
			setState(errorNextState(err, "failed"));
			setActionError(remoteConfigs.message(err));
		},
	});

	const verifyMutation = useMutation({
		mutationFn: async ({
			currentDoc,
		}: {
			currentDoc: RemoteDocument;
			draftContent: string;
			oldState: RemoteEditorState;
			token: number;
		}) => {
			const current = await remoteConfigs.verify(currentDoc.handle);
			if (
				!sameRemoteTarget(current, currentDoc) ||
				current.entry.id !== currentDoc.entry.id
			) {
				throw "RemoteDestinationChanged";
			}
			return current;
		},
		onSuccess: (current, { draftContent, oldState, token }) => {
			if (token !== sequence.current) return;
			setDoc(current);
			setReview(null);
			setState("idle");
			setNotice(
				oldState === "unconfirmed"
					? current.content === draftContent
						? "The current remote content matches the draft. The previous save result was not confirmed."
						: "The current remote content differs from the draft. Review again before saving."
					: "Loaded the current remote version; your draft is preserved.",
			);
		},
		onError: (err, { oldState, token }) => {
			if (token !== sequence.current) return;
			setActionError(remoteConfigs.message(err));
			setState(
				errorCode(err) === "RemoteDestinationChanged"
					? "destination-changed"
					: oldState,
			);
		},
	});

	function open(entry: RemoteEntry) {
		const token = ++sequence.current;
		setDoc(null);
		setReview(null);
		setState("busy");
		setActionError("");
		setNotice("");
		readMutation.mutate({
			envId: environmentId,
			entry,
			expectedAgent: agent,
			token,
		});
	}

	function preview() {
		if (!doc) return;
		const token = ++sequence.current;
		setReview(null);
		setState("busy");
		setActionError("");
		reviewMutation.mutate({
			currentDoc: doc,
			draftContent: draft,
			token,
		});
	}

	function save() {
		if (!review) return;
		const token = ++sequence.current;
		const reviewId = review.reviewId;
		setReview(null);
		setState("busy");
		setActionError("");
		saveMutation.mutate({ reviewId, token });
	}

	function reread() {
		if (!doc) return;
		const oldState = state;
		const token = ++sequence.current;
		setState("busy");
		setActionError("");
		verifyMutation.mutate({
			currentDoc: doc,
			draftContent: draft,
			oldState,
			token,
		});
	}

	function handleDraftChange(value: string) {
		sequence.current++;
		setDraft(value);
		setReview(null);
		setNotice("");
	}

	const entries = listQuery.data ?? [];
	const listing = listQuery.isLoading;
	const error =
		actionError ||
		(listQuery.isError ? remoteConfigs.message(listQuery.error) : "");
	const syntax = doc ? validateConfig(draft, doc.entry.format) : null;
	const protectedChange = doc
		? protectedProjects(doc.content, draft, doc.entry)
		: false;

	return {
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
	};
}
