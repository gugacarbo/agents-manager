import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "@/components/patterns";
import type { DesktopCloseAction } from "./use-coding-plans-page";

export function DesktopCloseDialog({
	action,
	onCancel,
	onConfirm,
}: {
	action: DesktopCloseAction | null;
	onCancel: () => void;
	onConfirm: () => void;
}) {
	const { t } = useTranslation();
	return (
		<ConfirmDialog
			open={action !== null}
			onOpenChange={(open) => !open && onCancel()}
			title={t("accounts.claude.closeDesktop.title")}
			description={
				action === "importChats"
					? t("accounts.claude.closeDesktop.importChats")
					: t("accounts.claude.closeDesktop.add")
			}
			confirmLabel={t("accounts.claude.closeDesktop.confirm")}
			cancelLabel={t("accounts.common.cancel")}
			onConfirm={onConfirm}
		/>
	);
}
