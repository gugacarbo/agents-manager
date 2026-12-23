import { useMutation, useQueryClient } from "@tanstack/react-query";
import type { Dispatch, RefObject, SetStateAction } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import {
	type ConfigDocument,
	configs,
	isExternalConflict,
	type StructuredRequest,
	structuredConfigs,
} from "@/lib/ipc/configs";
import { maskContent } from "@/lib/utils/editor-secrets";
import { invalidateAgentFiles } from "./invalidate-agent-state";
import type { StructuredPatch } from "./StructuredEditor";

type StructuredState = {
	patch: StructuredPatch;
	source: string;
} | null;

type ReviewedState = {
	draft: string;
	baseSha256: string;
} | null;

/**
 * Save/preview/reload actions for `ConfigEditor`, extracted to keep the
 * component under the component-size guard. Behaviour is unchanged: the
 * hook receives the component's current state values and setters on
 * every render, exactly like the closures it replaces.
 */
export function useConfigEditorActions(args: {
	base: ConfigDocument;
	baseRef: RefObject<ConfigDocument>;
	draft: string;
	source: string;
	structured: StructuredState;
	setBase: Dispatch<SetStateAction<ConfigDocument>>;
	setDraft: Dispatch<SetStateAction<string>>;
	setEditorSpans: Dispatch<SetStateAction<ConfigDocument["secretSpans"]>>;
	setMaskedDraft: Dispatch<SetStateAction<string>>;
	setStructured: Dispatch<SetStateAction<StructuredState>>;
	setStructuredDirty: Dispatch<SetStateAction<boolean>>;
	setMode: Dispatch<SetStateAction<"raw" | "structured">>;
	setConflict: Dispatch<SetStateAction<boolean>>;
	setNeedsReview: Dispatch<SetStateAction<boolean>>;
	setReviewing: Dispatch<SetStateAction<boolean>>;
	setReviewed: Dispatch<SetStateAction<ReviewedState>>;
	setError: Dispatch<SetStateAction<string>>;
	setBusy: Dispatch<SetStateAction<boolean>>;
	setTab: Dispatch<SetStateAction<"editor" | "diff">>;
}) {
	const { t } = useTranslation();
	const queryClient = useQueryClient();
	const {
		base,
		baseRef,
		draft,
		source,
		structured,
		setBase,
		setDraft,
		setEditorSpans,
		setMaskedDraft,
		setStructured,
		setStructuredDirty,
		setMode,
		setConflict,
		setNeedsReview,
		setReviewing,
		setReviewed,
		setError,
		setBusy,
		setTab,
	} = args;

	const reloadMutation = useMutation({
		mutationFn: () =>
			configs.read(baseRef.current.entry.path, baseRef.current.entry),
	});

	const rawSaveMutation = useMutation({
		mutationFn: ({
			path,
			content,
			expectedSha256,
		}: {
			path: string;
			content: string;
			expectedSha256: string;
		}) => configs.save(path, content, expectedSha256),
		onMutate: async () => {
			await queryClient.cancelQueries({ queryKey: ["configs"] });
		},
		onSettled: () => {
			void invalidateAgentFiles(queryClient);
		},
	});

	const structuredSaveMutation = useMutation({
		mutationFn: ({
			request,
			draftContent,
		}: {
			request: StructuredRequest;
			draftContent: string;
		}) => structuredConfigs.save(request, draftContent),
		onMutate: async () => {
			await queryClient.cancelQueries({ queryKey: ["configs"] });
		},
		onSettled: () => {
			void invalidateAgentFiles(queryClient);
		},
	});

	const previewMutation = useMutation({
		mutationFn: ({
			request,
			draftContent,
		}: {
			request: StructuredRequest;
			draftContent: string;
		}) => structuredConfigs.preview(request, draftContent),
	});

	async function reload(review: boolean) {
		setBusy(true);
		try {
			const current = await reloadMutation.mutateAsync();
			baseRef.current = current;
			setBase(current);
			if (!review) {
				setStructured(null);
				setStructuredDirty(false);
				setMode("raw");
				setDraft(current.content);
				setEditorSpans(current.secretSpans);
				setMaskedDraft(maskContent(current.content, current.secretSpans));
			}
			setConflict(false);
			setNeedsReview(review);
			setReviewing(review);
			// Snapshot exactly what was shown in the diff: any later draft edit
			// invalidates this confirmation (mirrors the remote editor).
			setReviewed(review ? { draft, baseSha256: current.sha256 } : null);
			setError("");
			if (review) setTab("diff");
		} catch (err) {
			setError(configs.message(err));
		} finally {
			setBusy(false);
		}
	}

	// One-click Save over the live diff below; SPEC-0001 Goal/Flow now
	// describe this flow (explicit review only gates overwrite after an
	// external conflict — see `reviewConfirmed`).
	async function save() {
		setBusy(true);
		try {
			const result = structured
				? await structuredSaveMutation.mutateAsync({
						request: {
							path: base.entry.path,
							expectedSha256: base.sha256,
							...structured.patch,
						},
						draftContent: structured.source,
					})
				: await rawSaveMutation.mutateAsync({
						path: base.entry.path,
						content: draft,
						expectedSha256: base.sha256,
					});
			const saved = { ...base, content: draft, sha256: result.sha256 };
			baseRef.current = saved;
			setBase(saved);
			const current = await reloadMutation.mutateAsync().catch((err) => {
				// A structured save may hold changes the draft never saw: keep the
				// old hash so the next save conflicts instead of dropping them.
				if (structured) {
					baseRef.current = base;
					setBase(base);
				}
				throw err;
			});
			if (current.sha256 !== result.sha256) {
				setConflict(true);
				setNeedsReview(true);
				setReviewing(false);
				setReviewed(null);
				return;
			}
			baseRef.current = current;
			setBase(current);
			// What was written may hold changes made elsewhere in the file.
			setDraft(current.content);
			setEditorSpans(current.secretSpans);
			setMaskedDraft(maskContent(current.content, current.secretSpans));
			setConflict(false);
			setNeedsReview(false);
			setReviewing(false);
			setReviewed(null);
			setStructured(null);
			setStructuredDirty(false);
			setMode("raw");
			setError("");
			// Covers both save paths: raw `configs.save` above and the
			// structured `structuredConfigs.save` branch.
			toast.success(t("configs.saved"));
		} catch (err) {
			if (isExternalConflict(err)) {
				setConflict(true);
				setNeedsReview(true);
				setReviewing(false);
				setReviewed(null);
			} else setError(configs.message(err));
		} finally {
			setBusy(false);
		}
	}

	async function preview(patch: StructuredPatch, toRaw: boolean) {
		setBusy(true);
		try {
			const result = await previewMutation.mutateAsync({
				request: {
					path: base.entry.path,
					expectedSha256: base.sha256,
					...patch,
				},
				draftContent: source,
			});
			setDraft(result.content);
			setEditorSpans(result.secretSpans);
			setMaskedDraft(maskContent(result.content, result.secretSpans));
			setStructured({ patch, source });
			setStructuredDirty(false);
			setTab("diff");
			if (toRaw) setMode("raw");
			setError("");
		} catch (err) {
			if (isExternalConflict(err)) setConflict(true);
			else setError(configs.message(err));
		} finally {
			setBusy(false);
		}
	}

	return { reload, save, preview };
}
