import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "@/components/patterns";
import type { LibraryItem } from "@/lib/ipc/library";
import { TARGET_STATUS_KEYS } from "./library-utils";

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
			? item.targets
					.map((target) =>
						t("library.targetsummaryentry", {
							path: target.path,
							status: t(TARGET_STATUS_KEYS[target.status]),
						}),
					)
					.join("; ")
			: null;

	return (
		<ConfirmDialog
			open={open}
			onOpenChange={onOpenChange}
			title={t("library.confirmdeletion")}
			description={
				!targetsSummary
					? t("library.deleteconfirmationdescription")
					: item.category === "rules"
						? t("library.deleteconfirmationdescriptionrule", {
								targets: targetsSummary,
							})
						: t("library.deleteconfirmationdescriptionwithtargets", {
								targets: targetsSummary,
							})
			}
			confirmLabel={t("library.confirmdelete")}
			cancelLabel={t("accounts.common.cancel")}
			variant="destructive"
			onConfirm={onConfirm}
		/>
	);
}
