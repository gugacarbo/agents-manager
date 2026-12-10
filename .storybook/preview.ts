import type { Preview } from "@storybook/react-vite";
import { HotkeysProvider } from "@tanstack/react-hotkeys";
import { createElement } from "react";
import { appHotkeys } from "../src/lib/utils/app-hotkeys";
import "../src/index.css";

if (typeof document !== "undefined") {
	document.documentElement.classList.add("dark");
}

const preview: Preview = {
	decorators: [
		(Story) =>
			createElement(HotkeysProvider, { appHotkeys }, createElement(Story)),
	],
	parameters: {
		controls: {
			matchers: {
				color: /(background|color)$/i,
				date: /Date$/i,
			},
		},
	},
};

export default preview;
