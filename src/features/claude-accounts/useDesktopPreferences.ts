import { useRef, useState } from "react";
import {
	applyClaudeDesktopPreferences,
	type DesktopPreferencePreview,
	type DesktopQuotaProfile_Serialize,
	previewClaudeDesktopPreferences,
	setClaudeDesktopPreferenceException,
	undoClaudeDesktopPreferences,
} from "@/lib/claude-accounts";
import { desktopAccountLabel } from "./account-label";
import type { PreferenceResult } from "./DesktopPreferenceResults";

type Busy = "Previewing" | "Saving exception" | "Applying" | "Undoing";
type BoundReview = {
	preview: DesktopPreferencePreview;
	referenceId: string;
	destinationIds: string[];
};

function preferenceError(kind: Busy, error: unknown) {
	const code = error instanceof Error ? error.message : error;
	if (
		typeof code === "string" &&
		/desktop_running|desktop is (open|running)/i.test(code)
	) {
		return "Close Claude Desktop completely, then try again.";
	}
	return kind === "Applying"
		? "Could not confirm the outcome. Check the destination before trying again with a new preview."
		: `${kind} did not complete. Check that Claude Desktop is closed and try again.`;
}

export function useDesktopPreferences({
	profiles,
	switching,
}: {
	profiles: DesktopQuotaProfile_Serialize[];
	switching: boolean;
}) {
	const [reference, setReference] = useState("");
	const [destinations, setDestinations] = useState<string[]>([]);
	const [review, setReview] = useState<BoundReview | null>(null);
	const [selection, setSelection] = useState<Record<string, string[]>>({});
	const [confirming, setConfirming] = useState(false);
	const [results, setResults] = useState<PreferenceResult[]>([]);
	const [busy, setBusy] = useState<Busy | null>(null);
	const [failure, setFailure] = useState("");
	const inFlight = useRef(false);
	const referenceId = profiles.some((profile) => profile.id === reference)
		? reference
		: (profiles.find((profile) => profile.is_default)?.id ??
			profiles[0]?.id ??
			"");
	const eligible = profiles.filter(
		(profile) => !profile.is_default && profile.id !== referenceId,
	);
	const selectedDestinations = eligible
		.map(({ id }) => id)
		.filter((id) => destinations.includes(id));
	const entries = Object.entries(selection).filter(
		([, fields]) => fields.length,
	);
	const itemCount = entries.reduce(
		(count, [, fields]) => count + fields.length,
		0,
	);
	const disabled = !!busy || switching || confirming;
	const currentReview =
		review &&
		review.referenceId === referenceId &&
		review.destinationIds.length === selectedDestinations.length &&
		review.destinationIds.every((id) => selectedDestinations.includes(id)) &&
		review.preview.destinations.every(({ destinationId }) =>
			selectedDestinations.includes(destinationId),
		)
			? review.preview
			: null;
	// Discard, rather than merely hide, a review for a different selection.
	if (review && !currentReview) clearReview();

	function name(id: string) {
		const profile = profiles.find((candidate) => candidate.id === id);
		return profile ? desktopAccountLabel(profile) : id;
	}

	function clearReview() {
		setReview(null);
		setConfirming(false);
		setSelection({});
		setFailure("");
	}

	async function run(kind: Busy, action: () => Promise<void>) {
		if (inFlight.current || switching) return;
		inFlight.current = true;
		setBusy(kind);
		setFailure("");
		try {
			await action();
		} catch (error) {
			setFailure(preferenceError(kind, error));
		} finally {
			inFlight.current = false;
			setBusy(null);
		}
	}

	async function loadReview(source: string, ids: string[]) {
		const destinationIds = [...new Set(ids)];
		const preview = await previewClaudeDesktopPreferences(
			source,
			destinationIds,
		);
		setReview({ preview, referenceId: source, destinationIds });
	}

	function preview(source: string, ids: string[]) {
		if (!source || !ids.length) return;
		void run("Previewing", async () => {
			clearReview();
			setReference(source);
			setDestinations(ids);
			await loadReview(source, ids);
		});
	}

	function updateException(
		destinationId: string,
		fieldId: string,
		enabled: boolean,
	) {
		if (!currentReview) return;
		const { reviewId } = currentReview;
		void run("Saving exception", async () => {
			clearReview();
			await setClaudeDesktopPreferenceException(
				reviewId,
				destinationId,
				fieldId,
				enabled,
			);
			await loadReview(referenceId, selectedDestinations);
		});
	}

	function apply() {
		if (!currentReview || !confirming || !itemCount) return;
		const { reviewId } = currentReview;
		void run("Applying", async () => {
			clearReview();
			const result = await applyClaudeDesktopPreferences(
				reviewId,
				Object.fromEntries(entries),
			);
			setResults((previous) => [
				...result.destinations.map((destination) => ({
					operationId: result.operationId,
					referenceId,
					destination,
				})),
				...previous.filter(
					({ destination }) =>
						!result.destinations.some(
							(next) => next.destinationId === destination.destinationId,
						),
				),
			]);
		});
	}

	function retry(result: PreferenceResult) {
		if (eligibleFor(result))
			preview(result.referenceId, [result.destination.destinationId]);
	}

	function eligibleFor(result: PreferenceResult) {
		return (
			profiles.some(({ id }) => id === result.referenceId) &&
			profiles.some(
				({ id, is_default }) =>
					!is_default && id === result.destination.destinationId,
			)
		);
	}

	function undo(result: PreferenceResult) {
		void run("Undoing", async () => {
			clearReview();
			const outcome = await undoClaudeDesktopPreferences(
				result.operationId,
				result.destination.destinationId,
			);
			setResults((previous) =>
				previous.map((entry) =>
					entry === result ? { ...entry, undo: outcome } : entry,
				),
			);
		});
	}

	function selectDestination(id: string, checked: boolean) {
		clearReview();
		setDestinations((previous) =>
			checked ? [...previous, id] : previous.filter((value) => value !== id),
		);
	}

	return {
		referenceId,
		eligible,
		selectedDestinations,
		entries,
		itemCount,
		disabled,
		currentReview,
		name,
		clearReview,
		preview,
		updateException,
		apply,
		retry,
		undo,
		selectDestination,
		setReference,
		setDestinations,
		busy,
		failure,
		selection,
		setSelection,
		setConfirming,
		confirming,
		results,
	};
}
