import { defineAppHotkeys } from "@tanstack/react-hotkeys";
import { i18n } from "@/lib/i18n";

// Getters so the names follow the current language when they are read.
export const appHotkeys = defineAppHotkeys({
	"palette.open": {
		hotkey: "Mod+K",
		meta: {
			get name() {
				return i18n.t("shell.hotkeys.openPalette");
			},
		},
	},
	"settings.open": {
		hotkey: "Mod+,",
		meta: {
			get name() {
				return i18n.t("shell.hotkeys.openSettings");
			},
		},
	},
	"sidebar.toggle": {
		hotkey: "Mod+B",
		meta: {
			get name() {
				return i18n.t("shell.hotkeys.toggleSidebar");
			},
		},
	},
});

declare module "@tanstack/react-hotkeys" {
	interface Register {
		appHotkeys: typeof appHotkeys;
	}
}
