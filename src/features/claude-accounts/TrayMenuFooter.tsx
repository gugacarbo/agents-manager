import { Power, X } from "lucide-react";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { quitApp } from "@/lib/ipc/tray";

/** Quit action of the tray popover with an inline, explained confirmation. */
export function TrayMenuFooter({
	isConfirmingQuit,
	onRequestQuit,
	onCancelQuit,
}: {
	isConfirmingQuit: boolean;
	onRequestQuit: () => void;
	onCancelQuit: () => void;
}) {
	const { t } = useTranslation();
	const quitRef = useRef<HTMLButtonElement>(null);
	const cancelRef = useRef<HTMLButtonElement>(null);
	const wasConfirmingRef = useRef(isConfirmingQuit);
	useEffect(() => {
		if (isConfirmingQuit) cancelRef.current?.focus();
		else if (wasConfirmingRef.current) quitRef.current?.focus();
		wasConfirmingRef.current = isConfirmingQuit;
	}, [isConfirmingQuit]);

	return (
		<footer className="flex flex-col gap-1.5 border-t border-border px-2.5 py-2">
			{isConfirmingQuit ? (
				<>
					<p className="text-xs leading-4 text-muted-foreground">
						{t("accounts.claude.tray.quitConfirmBody")}
					</p>
					<div className="grid grid-cols-2 gap-1.5">
						<Button
							ref={cancelRef}
							type="button"
							variant="outline"
							size="sm"
							onClick={onCancelQuit}
							className="gap-1.5 px-2"
						>
							<X className="size-3.5 shrink-0" aria-hidden="true" />
							{t("accounts.common.cancel")}
						</Button>
						<Button
							type="button"
							variant="destructive"
							size="sm"
							onClick={() => void quitApp()}
							className="gap-1.5 px-2"
						>
							<Power className="size-3.5 shrink-0" aria-hidden="true" />
							{t("accounts.claude.tray.confirmQuit")}
						</Button>
					</div>
				</>
			) : (
				<Button
					ref={quitRef}
					type="button"
					variant="ghost"
					size="sm"
					onClick={onRequestQuit}
					className="w-full justify-start gap-2 px-2 font-medium text-muted-foreground hover:bg-destructive/10 hover:text-destructive focus-visible:text-destructive"
				>
					<Power className="size-3.5 shrink-0" aria-hidden="true" />
					{t("accounts.claude.tray.quit")}
				</Button>
			)}
		</footer>
	);
}
