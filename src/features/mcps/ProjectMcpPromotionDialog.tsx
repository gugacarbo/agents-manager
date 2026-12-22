// cspell:ignore libraryreplacewarning savemcpdescription
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "@/components/patterns";

export function ProjectMcpPromotionDialog({
	name,
	replacing,
	pending,
	onClose,
	onConfirm,
}: {
	name: string;
	replacing: boolean;
	pending: boolean;
	onClose: () => void;
	onConfirm: () => void;
}) {
	const { t } = useTranslation();
	return (
		<ConfirmDialog
			open
			onOpenChange={(open) => {
				if (!open && !pending) onClose();
			}}
			title={t("projects.savemcptitle")}
			description={t(
				replacing
					? "projects.libraryreplacewarning"
					: "projects.savemcpdescription",
				{ name },
			)}
			confirmLabel={t("configs.promotetolibrary")}
			cancelLabel={t("mcps.cancel")}
			pending={pending}
			onConfirm={onConfirm}
		/>
	);
}
