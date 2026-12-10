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
			title="Confirm deletion"
			description={`Deleting this item affects these linked targets. Native copies are preserved.${targetsSummary}`}
			confirmLabel="Confirm delete"
			cancelLabel="Cancel"
			variant="destructive"
			onConfirm={onConfirm}
		/>
	);
}
