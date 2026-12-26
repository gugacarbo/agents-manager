import { createMemoryHistory } from "@tanstack/react-router";
import { clearMocks, mockWindows } from "@tauri-apps/api/mocks";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { i18n } from "@/lib/i18n";
import { createAppRouter } from "@/router";
import { ServiceUsagePage } from "./ServiceUsagePage";

const FAVORITES_KEY = "coding-plans-favorite-accounts";

const PANEL_TEXT = "Open the panel in your browser at https://app.sengi.run/";

const quotas = () => screen.getByRole("list", { name: "Quotas" });
const rows = () => screen.getByRole("list", { name: "Connections" });
const filter = (name: string) =>
	fireEvent.click(
		within(
			screen.getByRole("toolbar", { name: "Filter connections" }),
		).getByRole("button", { name }),
	);

function remove(name: string) {
	fireEvent.click(screen.getByRole("button", { name: `Remove ${name}` }));
	const dialog = screen.getByRole("alertdialog");
	expect(dialog).toHaveTextContent(`Removing ${name} only removes`);
	fireEvent.click(within(dialog).getByRole("button", { name: "Remove" }));
}

/** Which of the three mock connections a container mentions. */
const namesIn = (element: HTMLElement) =>
	["Acme Labs", "Cliente Beta", "Pessoal"].filter((name) =>
		element.textContent?.includes(name),
	);

beforeEach(() => {
	localStorage.removeItem(FAVORITES_KEY);
});

afterEach(async () => {
	cleanup();
	await i18n.changeLanguage("en");
});

describe("ServiceUsagePage", () => {
	it("says the data is sample data and offers no fake controls", () => {
		render(<ServiceUsagePage />);

		expect(screen.getByRole("note")).toHaveTextContent(
			"No provider is connected yet.",
		);
		expect(
			screen.queryByRole("button", { name: /refresh|update|add connection/i }),
		).toBeNull();
	});

	it("removes the quota card together with its connection", () => {
		render(<ServiceUsagePage />);
		expect(namesIn(quotas())).toEqual(["Acme Labs", "Cliente Beta", "Pessoal"]);

		remove("Cliente Beta");

		expect(namesIn(quotas())).toEqual(["Acme Labs", "Pessoal"]);
		expect(namesIn(rows())).toEqual(["Acme Labs", "Pessoal"]);
	});

	it.each([
		["Favorites", ["Acme Labs"], 1],
		["Runzivo", ["Acme Labs", "Cliente Beta"], 1],
		["runners.io", ["Pessoal"], 0],
	])(
		"applies the %s filter to rows, quotas and alert",
		(name, expected, alerts) => {
			render(<ServiceUsagePage />);
			filter(name);

			expect(namesIn(rows())).toEqual(expected);
			expect(namesIn(quotas())).toEqual(expected);
			expect(screen.queryAllByRole("alert")).toHaveLength(alerts);
			expect(screen.queryByText(PANEL_TEXT)).toBeNull();
		},
	);

	it("shows only the Sengi section under the Sengi filter", () => {
		render(<ServiceUsagePage />);
		expect(screen.getByText(PANEL_TEXT)).toBeVisible();

		filter("Sengi");

		expect(screen.getByText(PANEL_TEXT)).toBeVisible();
		expect(screen.queryByRole("link")).toBeNull();
		expect(screen.queryByRole("list")).toBeNull();
		expect(screen.queryByText("Quotas")).toBeNull();
		expect(screen.queryByText("Connections")).toBeNull();
		expect(screen.queryByText(/No favorites|No connections/)).toBeNull();
		expect(screen.queryByRole("alert")).toBeNull();
	});

	it("uses the favorites copy only for the favorites filter", () => {
		render(<ServiceUsagePage />);
		remove("Pessoal");

		filter("runners.io");
		expect(screen.getByText("No connections to show.")).toBeVisible();
		expect(screen.queryByText("No favorites yet.")).toBeNull();
		expect(screen.queryByRole("list")).toBeNull();

		filter("All");
		fireEvent.click(
			screen.getByRole("button", { name: "Remove Acme Labs from favorites" }),
		);
		filter("Favorites");
		expect(screen.getByText("No favorites yet.")).toBeVisible();
	});

	it("derives the attention strip and quota wording from the numbers", () => {
		render(<ServiceUsagePage />);

		const strip = screen.getByRole("alert");
		expect(strip).toHaveTextContent("1 connection near the limit");
		expect(strip).toHaveTextContent(
			"Acme Labs (Runzivo) has 8% remaining and renews in 6 days.",
		);
		const card = within(quotas()).getByRole("listitem", { name: /Acme Labs/ });
		expect(card).toHaveTextContent("8% remaining");
		expect(card).toHaveTextContent("$138.00 used of $150.00");
		expect(screen.getAllByText("Near limit")).toHaveLength(1);

		remove("Acme Labs");

		expect(screen.queryByRole("alert")).toBeNull();
		expect(screen.queryByText("Near limit")).toBeNull();
	});

	it("keeps favorites out of the shared store and names the star buttons", () => {
		render(<ServiceUsagePage />);
		const add = screen.getByRole("button", {
			name: "Add Pessoal to favorites",
		});
		expect(add).toHaveAttribute("aria-pressed", "false");

		fireEvent.click(add);

		expect(
			screen.getByRole("button", { name: "Remove Pessoal from favorites" }),
		).toHaveAttribute("aria-pressed", "true");
		filter("Favorites");
		expect(namesIn(rows())).toEqual(["Acme Labs", "Pessoal"]);
		expect(localStorage.getItem(FAVORITES_KEY)).toBeNull();
	});

	it("renders copy, money and relative times in pt-BR", async () => {
		await i18n.changeLanguage("pt-BR");
		render(<ServiceUsagePage />);

		expect(screen.getByRole("alert")).toHaveTextContent(
			"Acme Labs (Runzivo) tem 8% restante e renova em 6 dias.",
		);
		const card = within(screen.getByRole("list", { name: "Cotas" })).getByRole(
			"listitem",
			{ name: /Acme Labs/ },
		);
		expect(card).toHaveTextContent(/US\$\s138,00 usados de US\$\s150,00/);
		expect(card).toHaveTextContent("Atualizado há 4 minutos");
		expect(screen.getByRole("note")).toHaveTextContent("Dados de exemplo");
	});
});

describe("/service-usage route", () => {
	afterEach(() => {
		clearMocks();
		Reflect.deleteProperty(window, "__TAURI_INTERNALS__");
	});

	const load = async () => {
		const router = createAppRouter(
			createMemoryHistory({ initialEntries: ["/service-usage"] }),
		);
		await router.load();
		return router.state.location.pathname;
	};

	it("redirects to the home page outside Tauri", async () => {
		expect(await load()).toBe("/");
	});

	it("stays on the page in the desktop app", async () => {
		mockWindows("main");
		expect(await load()).toBe("/service-usage");
	});
});
