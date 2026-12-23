import { useMutation, useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { maskContent, type SecretSpan } from "@/lib/utils/editor-secrets";
import {
	PreviousVersionsDialog,
	type PreviousVersionsDialogProps,
} from "./PreviousVersionsDialog";

type VersionContent = { content: string; secretSpans: SecretSpan[] };

export type PreviousVersionsProps = {
	queryKey: readonly string[];
	list: () => Promise<{ id: string; createdAt: string }[]>;
	read: (id: string) => Promise<VersionContent>;
	restore: (id: string) => Promise<unknown>;
	current: VersionContent;
	language: PreviousVersionsDialogProps["language"];
	reveal?: boolean;
	disabled?: boolean;
	onRestored: () => Promise<void>;
	/** Runs after a restore attempt, to refetch what it may have changed. */
	onSettled: () => void;
	errorMessage: (error: unknown) => string;
};

export function PreviousVersions({
	queryKey,
	list,
	read,
	restore,
	current,
	language,
	reveal = false,
	disabled = false,
	onRestored,
	onSettled,
	errorMessage,
}: PreviousVersionsProps) {
	const { t } = useTranslation();
	const [open, setOpen] = useState(false);
	const [selected, setSelected] = useState<string | null>(null);
	const [confirming, setConfirming] = useState(false);
	const versions = useQuery({
		queryKey,
		queryFn: list,
		enabled: open,
		staleTime: 0,
	});
	const preview = useQuery({
		queryKey: [...queryKey, selected],
		queryFn: () => read(selected ?? ""),
		enabled: open && selected !== null,
		// The content holds secrets: do not keep it around.
		gcTime: 0,
	});
	const restoring = useMutation({
		mutationFn: restore,
		onSuccess: async () => {
			setOpen(false);
			await onRestored();
		},
		onSettled,
	});
	const error = versions.error ?? preview.error ?? restoring.error;
	const shown = (value: VersionContent) =>
		reveal ? value.content : maskContent(value.content, value.secretSpans);

	function reset(next: boolean) {
		setOpen(next);
		setSelected(null);
		setConfirming(false);
		restoring.reset();
	}

	return (
		<>
			<Button variant="outline" disabled={disabled} onClick={() => reset(true)}>
				{t("configs.previousversions")}
			</Button>
			<PreviousVersionsDialog
				open={open}
				onOpenChange={reset}
				versions={versions.data}
				selected={selected}
				onSelect={(id) => {
					setSelected(id);
					setConfirming(false);
				}}
				diff={
					preview.data
						? { current: shown(current), previous: shown(preview.data) }
						: null
				}
				language={language}
				confirming={confirming}
				busy={restoring.isPending}
				error={error ? errorMessage(error) : ""}
				onRestore={() => {
					if (!confirming) setConfirming(true);
					else if (selected) restoring.mutate(selected);
				}}
			/>
		</>
	);
}
