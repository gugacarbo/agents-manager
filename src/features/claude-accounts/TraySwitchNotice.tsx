import { ArrowLeft, X } from "lucide-react";
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";

/** Transient post-switch notice with an explicit way back to the previous account. */
export function TraySwitchNotice({
	accountLabel,
	onSwitchBack,
	onDismiss,
}: {
	accountLabel: string;
	onSwitchBack: () => void;
	onDismiss: () => void;
}) {
	const { t } = useTranslation();
	useEffect(() => {
		const timer = window.setTimeout(onDismiss, 8000);
		return () => window.clearTimeout(timer);
	}, [onDismiss]);
	return (
		<div
			role="status"
			className="flex items-center gap-1.5 border-b border-border bg-muted/40 px-2.5 py-1.5 text-xs"
		>
			<span className="min-w-0 flex-1 wrap-anywhere">
				{t("accounts.claude.tray.switchedTo", { account: accountLabel })}
			</span>
			<Button
				type="button"
				variant="outline"
				size="sm"
				onClick={onSwitchBack}
				className="shrink-0 gap-1 px-2"
			>
				<ArrowLeft className="size-3.5 shrink-0" aria-hidden="true" />
				{t("accounts.claude.tray.switchBack")}
			</Button>
			<Button
				type="button"
				variant="ghost"
				size="icon-sm"
				aria-label={t("accounts.claude.tray.dismissNotice")}
				title={t("accounts.claude.tray.dismissNotice")}
				onClick={onDismiss}
				className="shrink-0 p-0"
			>
				<X className="size-3.5" aria-hidden="true" />
			</Button>
		</div>
	);
}
