import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "@/components/patterns";
import type { LibraryItem } from "@/lib/ipc/library";

const statuses = {
	"in-sync": "In sync",
	drifted: "Drifted",
	"not-linked": "Not linked",
	"broken-symlink": "Broken symlink",
};

export function DeleteConfirmation({
	item,
	open,
	onOpenChange,
	onConfirm,
}: {
	item: LibraryItem;
	open: boolean;
	onOpenChange: (open: boolean) => void;
	onConfirm: () => void;
}) {
	const { t } = useTranslation();
	const targetsSummary =
		item.targets.length > 0
			? ` Linked targets: ${item.targets
					.map((target) => `${target.path} · ${statuses[target.status]}`)
					.join("; ")}.`
			: "";

	return (
		<ConfirmDialog
			open={open}
			onOpenChange={onOpenChange}
			title={t("library.confirmdeletion")}
			description={`Deleting this item affects these linked targets. Native copies are preserved.${targetsSummary}`}
			confirmLabel="Confirm delete"
			cancelLabel="Cancel"
			variant="destructive"
			onConfirm={onConfirm}
		/>
	);
}
