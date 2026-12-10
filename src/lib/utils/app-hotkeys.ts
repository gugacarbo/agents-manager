import { defineAppHotkeys } from "@tanstack/react-hotkeys";

export const appHotkeys = defineAppHotkeys({
	"palette.open": { hotkey: "Mod+K", meta: { name: "Open command palette" } },
	"settings.open": { hotkey: "Mod+,", meta: { name: "Open settings" } },
	"sidebar.toggle": { hotkey: "Mod+B", meta: { name: "Toggle sidebar" } },
});

declare module "@tanstack/react-hotkeys" {
	interface Register {
		appHotkeys: typeof appHotkeys;
	}
}
