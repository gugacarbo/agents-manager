import type { Meta, StoryObj } from "@storybook/react-vite";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { type ReactNode, useEffect } from "react";
import { expect, userEvent, within } from "storybook/test";
import { DesktopTitleBar } from "./DesktopTitleBar";

// The shared preview forces `dark` on <html>; this wrapper opts one story
// back into light theme and restores the class on unmount.
function LightTheme({ children }: { children: ReactNode }) {
	useEffect(() => {
		const root = document.documentElement;
		const hadDark = root.classList.contains("dark");
		root.classList.remove("dark");
		return () => {
			if (hadDark) root.classList.add("dark");
		};
	}, []);
	return <>{children}</>;
}

const meta = {
	title: "App/DesktopTitleBar",
	component: DesktopTitleBar,
	parameters: { layout: "fullscreen" },
	beforeEach: () => {
		mockWindows("main");
		mockIPC(() => null);
		return () => {
			delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
		};
	},
	decorators: [
		(Story) => (
			<div className="workspace-shell" data-desktop="true">
				<Story />
			</div>
		),
	],
} satisfies Meta<typeof DesktopTitleBar>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {
	play: async ({ canvasElement }) => {
		const canvas = within(canvasElement);
		const titleBar = canvas.getByTestId("desktop-title-bar");
		await expect(titleBar).toBeVisible();
		await expect(canvas.getByText("Agents Manager")).toBeVisible();
		// Locale-agnostic: the three window-control buttons are the only
		// buttons in the title bar (minimize, maximize/restore, close).
		const buttons = canvas.getAllByRole("button");
		await expect(buttons).toHaveLength(3);
		for (const button of buttons) await expect(button).toBeVisible();
		await userEvent.click(buttons[0] as HTMLElement);
	},
};

export const Light: Story = {
	decorators: [
		(Story) => (
			<LightTheme>
				<Story />
			</LightTheme>
		),
	],
	play: async ({ canvasElement }) => {
		const canvas = within(canvasElement);
		await expect(document.documentElement.classList.contains("dark")).toBe(
			false,
		);
		await expect(canvas.getByTestId("desktop-title-bar")).toBeVisible();
	},
};
