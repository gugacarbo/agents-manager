import { useAppHotkeys, useFormatForDisplay } from "@tanstack/react-hotkeys";

export function SettingsHotkeyHint() {
	const hotkey = useAppHotkeys()["settings.open"]?.hotkey;
	const format = useFormatForDisplay();
	return hotkey ? (
		<span aria-hidden="true" className="ml-auto text-xs text-muted-foreground">
			{format(hotkey)}
		</span>
	) : null;
}
