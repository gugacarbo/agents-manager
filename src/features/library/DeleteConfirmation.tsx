import {
	AlertDialog,
	AlertDialogAction,
	AlertDialogCancel,
	AlertDialogContent,
	AlertDialogDescription,
	AlertDialogFooter,
	AlertDialogHeader,
	AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import type { LibraryItem } from "@/lib/library";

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
	return (
		<AlertDialog open={open} onOpenChange={onOpenChange}>
			<AlertDialogContent>
				<AlertDialogHeader>
					<AlertDialogTitle>Confirm deletion</AlertDialogTitle>
					<AlertDialogDescription>
						Deleting this item affects these linked targets. Native copies are
						preserved.
					</AlertDialogDescription>
				</AlertDialogHeader>
				{item.targets.length > 0 && (
					<ul className="space-y-1 text-muted-foreground">
						{item.targets.map((target) => (
							<li key={target.path} className="font-mono text-xs wrap-anywhere">
								{target.path} · {statuses[target.status]}
							</li>
						))}
					</ul>
				)}
				<AlertDialogFooter>
					<AlertDialogCancel>Cancel</AlertDialogCancel>
					<AlertDialogAction variant="destructive" onClick={onConfirm}>
						Confirm delete
					</AlertDialogAction>
				</AlertDialogFooter>
			</AlertDialogContent>
		</AlertDialog>
	);
}
