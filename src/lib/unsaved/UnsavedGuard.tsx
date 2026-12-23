import { useBlocker, useRouter } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "@/components/patterns";
import type { DirtyGuard } from "./use-dirty-guard";

interface DiscardDialogProps {
	open: boolean;
	description?: string;
	onCancel: () => void;
	onConfirm: () => void;
}

function DiscardDialog({
	open,
	description,
	onCancel,
	onConfirm,
}: DiscardDialogProps) {
	const { t } = useTranslation();
	return (
		<ConfirmDialog
			open={open}
			onOpenChange={(next) => {
				if (!next) onCancel();
			}}
			title={t("mcps.discardtitle")}
			description={description ?? t("patterns.unsaveddescription")}
			confirmLabel={t("mcps.discard")}
			cancelLabel={t("mcps.cancel")}
			variant="destructive"
			// The dialog closes through `open`; closing by itself would read
			// as a cancel right after confirming.
			keepOpenOnConfirm
			onConfirm={onConfirm}
		/>
	);
}

/** Route changes and reloads, which the page itself cannot intercept. */
function RouteBlocker({
	isDirty,
	description,
}: {
	isDirty: () => boolean;
	description?: string;
}) {
	const blocker = useBlocker({
		shouldBlockFn: ({ current, next }) =>
			current.pathname !== next.pathname && isDirty(),
		enableBeforeUnload: isDirty,
		withResolver: true,
	});
	return (
		<DiscardDialog
			open={blocker.status === "blocked"}
			description={description}
			onCancel={() => blocker.reset?.()}
			onConfirm={() => blocker.proceed?.()}
		/>
	);
}

export function UnsavedGuard({
	guard,
	description,
}: {
	guard: DirtyGuard;
	description?: string;
}) {
	const router = useRouter({ warn: false });
	return (
		<>
			<DiscardDialog
				open={guard.discardOpen}
				description={description}
				onCancel={guard.cancelDiscard}
				onConfirm={guard.confirmDiscard}
			/>
			{router ? (
				<RouteBlocker isDirty={guard.isDirty} description={description} />
			) : null}
		</>
	);
}
