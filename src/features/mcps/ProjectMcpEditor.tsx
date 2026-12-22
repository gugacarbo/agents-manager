import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmDialog, ErrorState } from "@/components/patterns";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import type { Server } from "@/lib/utils/structured";
import { type McpChange, McpChangeReview } from "./McpChangeReview";
import { McpGlobalSection } from "./McpGlobalSection";
import type { McpCatalogEntry, McpDestination } from "./mcp-data";
import { writeStatus } from "./mcp-validation";
import { useDirtyGuard } from "./use-dirty-guard";
import type { useMcps } from "./use-mcps";

type SaveInput = {
	server: Server;
	enabledIn: Record<string, boolean>;
	originalName?: string;
};

export function ProjectMcpEditor({
	entry,
	names,
	destinations,
	projectId,
	mcps,
	onClose,
}: {
	entry: McpCatalogEntry | null;
	names: string[];
	destinations: McpDestination[];
	projectId: string;
	mcps: ReturnType<typeof useMcps>;
	onClose: () => void;
}) {
	const { t } = useTranslation();
	const guard = useDirtyGuard();
	const [review, setReview] = useState<{
		input: SaveInput;
		changes: McpChange[];
		chooseCopy: boolean;
	} | null>(null);
	const [reviewFailed, setReviewFailed] = useState(false);
	const server = entry?.locations[0]?.server ?? entry?.library?.server;

	async function save(input: SaveInput, copy: boolean) {
		const ok = await mcps.saveGlobal(input, projectId, copy);
		if (ok) {
			setReview(null);
			onClose();
		} else setReviewFailed(true);
		return ok;
	}

	function requestSave(input: SaveInput): Promise<boolean> {
		const changes: McpChange[] = [];
		let chooseCopy = false;
		for (const destination of destinations) {
			const status = writeStatus(
				destination,
				{ ...input.server, enabled: input.enabledIn[destination.id] ?? false },
				input.originalName,
				true,
			);
			if (status === "remove" || status === "replace") {
				changes.push({ path: destination.path, operation: status });
				if (status === "remove") chooseCopy = true;
			}
		}
		if (changes.length) {
			setReviewFailed(false);
			setReview({ input, changes, chooseCopy });
			return Promise.resolve(false);
		}
		return save(input, false);
	}
	return (
		<>
			<Dialog
				open
				onOpenChange={(open) => {
					if (!open && !mcps.pending) guard.requestAction(onClose);
				}}
			>
				<DialogContent className="max-h-11/12 overflow-y-auto p-0 sm:max-w-2xl">
					<DialogHeader className="sr-only">
						<DialogTitle>{t("projects.sharedmcp")}</DialogTitle>
						<DialogDescription>
							{t("projects.sharedmcpdescription")}
						</DialogDescription>
					</DialogHeader>
					{mcps.actionError && <ErrorState message={mcps.actionError} />}
					<McpGlobalSection
						key={entry?.name ?? "new"}
						server={server}
						names={names}
						destinations={destinations}
						pending={mcps.pending}
						projectScope
						onDirtyChange={guard.setDirty}
						onSave={requestSave}
						onSavedName={() => undefined}
					/>
				</DialogContent>
			</Dialog>
			{review && (
				<McpChangeReview
					changes={review.changes}
					chooseCopy={review.chooseCopy}
					pending={mcps.pending}
					error={reviewFailed ? mcps.actionError : undefined}
					onClose={() => setReview(null)}
					onConfirm={(copy) => void save(review.input, copy)}
				/>
			)}
			<ConfirmDialog
				open={guard.discardOpen}
				onOpenChange={(open) => {
					if (!open) guard.cancelDiscard();
				}}
				title={t("mcps.discardtitle")}
				description={t("mcps.discarddescription")}
				confirmLabel={t("mcps.discard")}
				cancelLabel={t("mcps.cancel")}
				variant="destructive"
				onConfirm={guard.confirmDiscard}
			/>
		</>
	);
}
