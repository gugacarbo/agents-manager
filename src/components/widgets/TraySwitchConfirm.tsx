import { ArrowRightLeft, X } from "lucide-react";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";

export function TraySwitchConfirm({
	label,
	prompt,
	actionLabel,
	isBusy,
	onCancel,
	onConfirm,
}: {
	label: string;
	prompt: string;
	actionLabel: string;
	isBusy: boolean;
	onCancel: () => void;
	onConfirm: () => void;
}) {
	const { t } = useTranslation();
	const cancelRef = useRef<HTMLButtonElement>(null);
	useEffect(() => cancelRef.current?.focus(), []);
	return (
		// biome-ignore lint/a11y/useSemanticElements: non-form confirmation prompt group inside tray card.
		<div
			role="group"
			aria-label={t("widgets.confirmswitchto", { label })}
			className="flex flex-col gap-2"
		>
			<p className="text-2xs h-4 truncate leading-4 font-medium text-foreground">
				{prompt}
			</p>
			<div className="grid grid-cols-2 gap-1.5">
				<Button
					ref={cancelRef}
					type="button"
					variant="outline"
					size="sm"
					disabled={isBusy}
					onClick={onCancel}
					className="text-2xs h-7 gap-1 font-medium"
				>
					<X className="size-3.5 shrink-0" aria-hidden="true" />
					{t("accounts.common.cancel")}
				</Button>
				<Button
					type="button"
					variant="default"
					size="sm"
					disabled={isBusy}
					onClick={onConfirm}
					className="text-2xs h-7 gap-1 font-medium"
				>
					<ArrowRightLeft className="size-3.5 shrink-0" aria-hidden="true" />
					{actionLabel}
				</Button>
			</div>
		</div>
	);
}
