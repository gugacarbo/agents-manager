import {
	createMemoryHistory,
	createRootRoute,
	createRoute,
	createRouter,
	Outlet,
	RouterProvider,
} from "@tanstack/react-router";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useEffect } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { UnsavedGuard } from "./UnsavedGuard";
import { useDirtyGuard } from "./use-dirty-guard";

afterEach(cleanup);

function Editor() {
	const guard = useDirtyGuard();
	useEffect(() => guard.setDirty(true), [guard.setDirty]);
	return (
		<>
			<h1>editor</h1>
			<UnsavedGuard guard={guard} />
		</>
	);
}

// The router and dialog mount asynchronously; allow for a loaded machine.
const slow = { timeout: 5000 };

function setup() {
	const root = createRootRoute({ component: Outlet });
	const router = createRouter({
		routeTree: root.addChildren([
			createRoute({
				getParentRoute: () => root,
				path: "/",
				component: Editor,
			}),
			createRoute({
				getParentRoute: () => root,
				path: "/other",
				component: () => <h1>other</h1>,
			}),
		]),
		history: createMemoryHistory({ initialEntries: ["/"] }),
	});
	render(<RouterProvider router={router} />);
	return router;
}

describe("UnsavedGuard", () => {
	it("keeps the draft until the user confirms leaving the route", async () => {
		const router = setup();
		await screen.findByText("editor", {}, slow);
		void router.navigate({ to: "/other" });
		fireEvent.click(
			await screen.findByRole("button", { name: "Cancel" }, slow),
		);
		expect(router.state.location.pathname).toBe("/");

		void router.navigate({ to: "/other" });
		fireEvent.click(
			await screen.findByRole("button", { name: "Discard" }, slow),
		);
		await screen.findByText("other", {}, slow);
	}, 30_000);
});
