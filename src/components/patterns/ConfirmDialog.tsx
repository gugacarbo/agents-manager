import { useRef } from "react";
import { useTranslation } from "react-i18next";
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

export interface ConfirmDialogProps {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	title: string;
	description: string;
	confirmLabel?: string;
	cancelLabel?: string;
	variant?: "default" | "destructive";
	pending?: boolean;
	keepOpenOnConfirm?: boolean;
	error?: string;
	onConfirm: () => void;
}

export function ConfirmDialog({
	open,
	onOpenChange,
	title,
	description,
	confirmLabel,
	cancelLabel,
	variant = "default",
	pending = false,
	keepOpenOnConfirm = false,
	error,
	onConfirm,
}: ConfirmDialogProps) {
	const { t } = useTranslation();
	// The dialog is controlled without a trigger, so it has to remember itself
	// which element to give the focus back to.
	const originRef = useRef<HTMLElement | null>(null);
	return (
		<AlertDialog
			open={open}
			onOpenChange={(nextOpen) => {
				if (!pending) {
					onOpenChange(nextOpen);
				}
			}}
		>
			<AlertDialogContent
				onOpenAutoFocus={() => {
					originRef.current = document.activeElement as HTMLElement | null;
				}}
				onCloseAutoFocus={(event) => {
					event.preventDefault();
					const origin = originRef.current;
					if (origin?.isConnected && !origin.matches(":disabled")) {
						origin.focus();
					} else {
						document.getElementById("main-content")?.focus();
					}
				}}
			>
				<AlertDialogHeader>
					<AlertDialogTitle>{title}</AlertDialogTitle>
					<AlertDialogDescription>{description}</AlertDialogDescription>
					{error && (
						<p role="alert" className="text-sm text-destructive">
							{error}
						</p>
					)}
				</AlertDialogHeader>
				<AlertDialogFooter>
					<AlertDialogCancel disabled={pending}>
						{cancelLabel ?? t("accounts.common.cancel")}
					</AlertDialogCancel>
					<AlertDialogAction
						variant={variant}
						disabled={pending}
						onClick={(event) => {
							if (keepOpenOnConfirm) event.preventDefault();
							onConfirm();
						}}
					>
						{confirmLabel ?? t("patterns.confirm")}
					</AlertDialogAction>
				</AlertDialogFooter>
			</AlertDialogContent>
		</AlertDialog>
	);
}
