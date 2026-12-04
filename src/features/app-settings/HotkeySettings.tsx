import {
	type AppHotkeyId,
	useAppHotkeyList,
	useCustomHotkeys,
	useFormatForDisplay,
	useHotkeyRecorder,
} from "@tanstack/react-hotkeys";
import { useState } from "react";
import { Button } from "@/components/ui/button";

function ShortcutRow({ id }: { id: AppHotkeyId }) {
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
		validate: (hotkey, context) =>
			findConflicts(id, hotkey, context).length === 0 ||
			"Shortcut already in use.",
		onReject: () => setError("Shortcut already in use."),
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
					? "Press keys, then Enter"
					: item.hotkey
						? format(item.hotkey)
						: "Unassigned"}
			</Button>
			<Button variant="ghost" size="sm" onClick={() => resetCustomHotkey(id)}>
				Reset
			</Button>
			{error ? (
				<p className="w-full text-sm text-destructive" role="alert">
					{error}
				</p>
			) : null}
		</div>
	);
}
export function HotkeySettings() {
	const items = useAppHotkeyList();
	return (
		<section aria-labelledby="shortcuts-heading">
			<h2
				id="shortcuts-heading"
				className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
			>
				Keyboard shortcuts
			</h2>
			<div className="mt-3 rounded-lg border border-border bg-card">
				{items.map(({ appHotkey }) => (
					<ShortcutRow key={appHotkey.id} id={appHotkey.id} />
				))}
			</div>
		</section>
	);
}
