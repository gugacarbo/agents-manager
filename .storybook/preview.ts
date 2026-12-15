import type { Preview } from "@storybook/react-vite";
import { HotkeysProvider } from "@tanstack/react-hotkeys";
import { createElement } from "react";
import { appHotkeys } from "../src/lib/utils/app-hotkeys";
import "../src/index.css";

if (typeof document !== "undefined") {
	document.documentElement.classList.add("dark");
}

const preview: Preview = {
	globalTypes: {
		theme: {
			description: "Component color theme",
			toolbar: {
				icon: "circlehollow",
				dynamicTitle: true,
				items: [
					{ value: "light", icon: "sun", title: "Light" },
					{ value: "dark", icon: "moon", title: "Dark" },
				],
				name: "Theme",
				title: "Theme",
			},
		},
	},
	decorators: [
		(Story, context) => {
			const theme = context.globals.theme as string | undefined;
			if (typeof document !== "undefined") {
				document.documentElement.classList.toggle("dark", theme !== "light");
			}
			return Story();
		},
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
