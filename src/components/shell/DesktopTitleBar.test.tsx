import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { DesktopTitleBar } from "./DesktopTitleBar";

beforeEach(() => {
	mockWindows("main");
	mockIPC(() => null);
});

afterEach(() => {
	cleanup();
	delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
});

describe("DesktopTitleBar", () => {
	it("renders a header landmark with a labelled window-controls group", async () => {
		render(<DesktopTitleBar />);
		const bar = screen.getByTestId("desktop-title-bar");
		expect(bar.tagName).toBe("HEADER");
		expect(bar.querySelector("fieldset legend")?.textContent).toBe(
			"Window controls",
		);
		expect(bar.querySelector("legend")?.className).toContain("sr-only");
		expect(
			await screen.findByRole("button", { name: "Maximize window" }),
		).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Minimize window" }),
		).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Close window" }),
		).toBeInTheDocument();
	});
});
