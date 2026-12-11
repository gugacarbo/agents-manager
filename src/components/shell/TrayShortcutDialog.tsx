import { Keyboard } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Kbd, KbdGroup } from "@/components/ui/kbd";
import {
	captureShortcutFromKeyEvent,
	formatShortcutParts,
} from "@/lib/utils/shortcut";

interface TrayShortcutDialogProps {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	currentShortcut: string | null;
	isPending: boolean;
	onSave: (shortcut: string | null) => void;
}

export function TrayShortcutDialog({
	open,
	onOpenChange,
	currentShortcut,
	isPending,
	onSave,
}: TrayShortcutDialogProps) {
	const { t } = useTranslation();
	const [draftShortcut, setDraftShortcut] = useState<string | null>(
		currentShortcut,
	);
	const [validationError, setValidationError] = useState<string | null>(null);
	const recorderRef = useRef<HTMLButtonElement>(null);

	useEffect(() => {
		if (open) {
			setDraftShortcut(currentShortcut);
			setValidationError(null);
		}
	}, [open, currentShortcut]);

	// Capture at window level: WebKit (macOS) does not focus buttons on click and
	// Radix may hand focus back to the trigger, so element-level handlers miss keys.
	useEffect(() => {
		if (!open) return;
		const handler = (event: KeyboardEvent) => {
			const noModifier =
				!event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey;
			if (noModifier && (event.key === "Escape" || event.key === "Tab")) {
				return;
			}
			event.preventDefault();
			event.stopPropagation();
			const result = captureShortcutFromKeyEvent(event);
			if (!result) return;
			if ("error" in result) {
				setValidationError(result.error);
				return;
			}
			setDraftShortcut(result.shortcut);
			setValidationError(null);
		};
		window.addEventListener("keydown", handler, true);
		return () => window.removeEventListener("keydown", handler, true);
	}, [open]);

	const parts = draftShortcut ? formatShortcutParts(draftShortcut) : [];

	return (
		<Dialog open={open} onOpenChange={onOpenChange}>
			<DialogContent
				className="sm:max-w-md"
				data-shortcut-recorder="true"
				onOpenAutoFocus={(event) => {
					event.preventDefault();
					recorderRef.current?.focus();
				}}
			>
				<DialogHeader>
					<DialogTitle>{t("shell.traymenushortcut")}</DialogTitle>
					<DialogDescription>
						{t("shell.pressakeycombinationto")}
					</DialogDescription>
				</DialogHeader>

				<div className="space-y-2">
					<Button
						ref={recorderRef}
						type="button"
						variant="outline"
						aria-label={t("shell.shortcutrecorder")}
						className="h-auto w-full justify-between px-3 py-3 font-normal"
					>
						<span className="flex items-center gap-2 text-sm text-muted-foreground">
							<Keyboard className="size-4 shrink-0" aria-hidden="true" />
							<span>
								{parts.length > 0 ? "Shortcut" : "Press keys to record…"}
							</span>
						</span>
						{parts.length > 0 ? (
							<KbdGroup>
								{parts.map((part) => (
									<Kbd key={part}>{part}</Kbd>
								))}
							</KbdGroup>
						) : (
							<span className="text-xs text-muted-foreground">
								{t("settings.shortcuts.notSet")}
							</span>
						)}
					</Button>
					{validationError ? (
						<p role="alert" className="text-xs text-destructive">
							{validationError}
						</p>
					) : (
						<p className="text-xs text-muted-foreground">
							{t("shell.combinectrlaltshiftor")}
						</p>
					)}
				</div>

				<DialogFooter className="sm:justify-between">
					<Button
						type="button"
						variant="ghost"
						disabled={isPending || draftShortcut === null}
						onClick={() => {
							setDraftShortcut(null);
							setValidationError(null);
							recorderRef.current?.focus();
						}}
					>
						{t("shell.clear")}
					</Button>
					<div className="flex flex-col-reverse gap-2 sm:flex-row">
						<Button
							type="button"
							variant="outline"
							disabled={isPending}
							onClick={() => onOpenChange(false)}
						>
							{t("accounts.common.cancel")}
						</Button>
						<Button
							type="button"
							variant="default"
							disabled={isPending || Boolean(validationError)}
							onClick={() => onSave(draftShortcut)}
						>
							{isPending ? "Saving…" : "Save"}
						</Button>
					</div>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}
