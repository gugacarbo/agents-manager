import { cleanup, render, screen } from "@testing-library/react";
import { act } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { ThemeProvider, useTheme } from "./ThemeProvider";

function ThemeProbe() {
	const { theme } = useTheme();
	return <span>{theme}</span>;
}

afterEach(() => {
	cleanup();
	localStorage.clear();
	document.documentElement.className = "";
});

describe("ThemeProvider", () => {
	it("follows theme changes from other windows via the storage event", async () => {
		localStorage.setItem("agents-manager-theme", "dark");
		render(
			<ThemeProvider>
				<ThemeProbe />
			</ThemeProvider>,
		);
		expect(screen.getByText("dark")).toBeInTheDocument();

		await act(async () => {
			window.dispatchEvent(
				new StorageEvent("storage", {
					key: "agents-manager-theme",
					newValue: "light",
				}),
			);
		});
		expect(screen.getByText("light")).toBeInTheDocument();
		expect(document.documentElement.classList.contains("dark")).toBe(false);
	});

	it("ignores storage events for other keys", async () => {
		render(
			<ThemeProvider storageKey="test-theme">
				<ThemeProbe />
			</ThemeProvider>,
		);
		await act(async () => {
			window.dispatchEvent(
				new StorageEvent("storage", {
					key: "another-key",
					newValue: "light",
				}),
			);
		});
		expect(screen.getByText("dark")).toBeInTheDocument();
	});
});
