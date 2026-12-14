import { HotkeysProvider } from "@tanstack/react-hotkeys";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { FolderOpen, LayoutGrid, Library, Users } from "lucide-react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { appHotkeys } from "@/lib/utils/app-hotkeys";
import { CommandPalette } from "./command-palette";

beforeAll(() => {
	// jsdom has no native <dialog> modal support.
	Object.defineProperty(HTMLDialogElement.prototype, "showModal", {
		value(this: HTMLDialogElement) {
			this.open = true;
		},
		configurable: true,
	});
	Object.defineProperty(HTMLDialogElement.prototype, "close", {
		value(this: HTMLDialogElement) {
			this.open = false;
		},
		configurable: true,
	});
});

afterEach(() => {
	cleanup();
	vi.clearAllMocks();
});

describe("CommandPalette", () => {
	it("derives navigation items from the provided links (incl. desktop-only entries)", async () => {
		const onNavigate = vi.fn();
		render(
			<HotkeysProvider appHotkeys={appHotkeys}>
				<CommandPalette
					navigationItems={[
						{ to: "/", label: "Agents", icon: LayoutGrid },
						{ to: "/projects", label: "Projects", icon: FolderOpen },
						{ to: "/library", label: "Library", icon: Library },
						{ to: "/accounts", label: "Coding plans", icon: Users },
					]}
					onNavigate={onNavigate}
					onRefreshAgents={vi.fn()}
				/>
			</HotkeysProvider>,
		);

		fireEvent.click(screen.getByRole("button", { name: /search/i }));

		expect(await screen.findByText("Projects")).toBeInTheDocument();
		expect(screen.getByText("Library")).toBeInTheDocument();
		expect(screen.getByText("Coding plans")).toBeInTheDocument();

		fireEvent.click(screen.getByText("Coding plans"));
		expect(onNavigate).toHaveBeenCalledWith("/accounts");
	});
});
