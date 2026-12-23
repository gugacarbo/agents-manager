import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { type ConfigDocument, configs } from "@/lib/ipc/configs";
import { configBackups } from "@/lib/ipc/configs-backups";
import { maskContent } from "@/lib/utils/editor-secrets";
import { invalidateAgentFiles } from "./invalidate-agent-state";
import { PreviousVersionsDialog } from "./PreviousVersionsDialog";

export function PreviousVersions({
	base,
	reveal,
	disabled,
	onRestored,
}: {
	base: ConfigDocument;
	reveal: boolean;
	disabled: boolean;
	onRestored: () => Promise<void>;
}) {
	const { t } = useTranslation();
	const queryClient = useQueryClient();
	const { path, format } = base.entry;
	const [open, setOpen] = useState(false);
	const [selected, setSelected] = useState<string | null>(null);
	const [confirming, setConfirming] = useState(false);
	const versions = useQuery({
		queryKey: ["config-backups", path],
		queryFn: () => configBackups.list(path),
		enabled: open,
		staleTime: 0,
	});
	const preview = useQuery({
		queryKey: ["config-backups", path, selected],
		queryFn: () => configBackups.read(path, selected ?? ""),
		enabled: open && selected !== null,
		// The content holds secrets: do not keep it around.
		gcTime: 0,
	});
	const restore = useMutation({
		mutationFn: (id: string) => configBackups.restore(path, id, base.sha256),
		onSuccess: async () => {
			setOpen(false);
			await onRestored();
			toast.success(t("configs.versionrestored"));
		},
		onSettled: () => {
			void invalidateAgentFiles(queryClient);
		},
	});
	const error = versions.error ?? preview.error ?? restore.error;

	function reset(next: boolean) {
		setOpen(next);
		setSelected(null);
		setConfirming(false);
		restore.reset();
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
						? {
								current: reveal
									? base.content
									: maskContent(base.content, base.secretSpans),
								previous: reveal
									? preview.data.content
									: maskContent(preview.data.content, preview.data.secretSpans),
							}
						: null
				}
				language={format}
				confirming={confirming}
				busy={restore.isPending}
				error={error ? configs.message(error) : ""}
				onRestore={() => {
					if (!confirming) setConfirming(true);
					else if (selected) restore.mutate(selected);
				}}
			/>
		</>
	);
}
