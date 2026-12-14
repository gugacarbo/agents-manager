import {
	type AppHotkeyId,
	useAppHotkeyList,
	useCustomHotkeys,
	useFormatForDisplay,
	useHotkeyRecorder,
} from "@tanstack/react-hotkeys";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { shortcutsConflict } from "@/lib/utils/shortcut";

function ShortcutRow({
	id,
	trayShortcut,
}: {
	id: AppHotkeyId;
	trayShortcut: string | null;
}) {
	const { t } = useTranslation();
	const item = useAppHotkeyList().find(
		({ appHotkey }) => appHotkey.id === id,
	)?.appHotkey;
	const format = useFormatForDisplay();
	const { findConflicts, setCustomHotkey, resetCustomHotkey } =
		useCustomHotkeys();
	const [error, setError] = useState("");
	const recorder = useHotkeyRecorder({
		maxSteps: Infinity,
		detectConflicts: true,
		validate: (hotkey, context) => {
			if (
				typeof hotkey === "string" &&
				shortcutsConflict(hotkey, trayShortcut)
			) {
				return t("settings.shortcuts.trayShortcutConflict");
			}
			return (
				findConflicts(id, hotkey, context).length === 0 ||
				t("settings.shortcuts.alreadyInUse")
			);
		},
		onReject: (rejection) => {
			setError(rejection.message ?? t("settings.shortcuts.alreadyInUse"));
		},
		onRecord: (hotkey, context) => {
			setError("");
			setCustomHotkey(id, hotkey, context);
		},
	});
	if (!item) return null;
	return (
		<div className="flex flex-wrap items-center gap-2 border-b border-border p-4 last:border-0">
			<span className="min-w-0 flex-1 text-sm">{item.meta?.name}</span>
			<Button
				variant="outline"
				size="sm"
				onClick={() => {
					setError("");
					recorder.startRecording();
				}}
			>
				{recorder.isRecording
					? t("settings.shortcuts.pressKeysThenEnter")
					: item.hotkey
						? format(item.hotkey)
						: t("settings.shortcuts.unassigned")}
			</Button>
			<Button variant="ghost" size="sm" onClick={() => resetCustomHotkey(id)}>
				{t("settings.shortcuts.reset")}
			</Button>
			{error ? (
				<p className="w-full text-sm text-destructive" role="alert">
					{error}
				</p>
			) : null}
		</div>
	);
}
export function HotkeySettings({
	trayShortcut = null,
}: {
	trayShortcut?: string | null;
}) {
	const { t } = useTranslation();
	const items = useAppHotkeyList();
	return (
		<section aria-labelledby="shortcuts-heading">
			<h2
				id="shortcuts-heading"
				className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
			>
				{t("settings.shortcuts.keyboardShortcuts")}
			</h2>
			<div className="mt-3 rounded-lg border border-border bg-card">
				{items.map(({ appHotkey }) => (
					<ShortcutRow
						key={appHotkey.id}
						id={appHotkey.id}
						trayShortcut={trayShortcut}
					/>
				))}
			</div>
		</section>
	);
}
