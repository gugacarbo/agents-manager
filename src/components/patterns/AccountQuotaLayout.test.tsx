import { cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { i18n } from "@/lib/i18n";
import { AccountQuotaRow } from "./AccountQuotaLayout";

function renderRow(percent: number, meaning: "used" | "remaining") {
	render(
		<AccountQuotaRow
			label="Weekly quota"
			shortLabel="7d"
			percent={percent}
			meaning={meaning}
			reset={null}
		/>,
	);
	return within(screen.getByRole("group", { name: "Weekly quota" }));
}

describe("AccountQuotaRow severity and meaning", () => {
	afterEach(async () => {
		cleanup();
		await i18n.changeLanguage("en");
	});

	it("colors remaining quota by what is left in English", () => {
		const row = renderRow(100, "remaining");
		expect(row.getByRole("progressbar", { hidden: true })).toHaveAttribute(
			"data-tone",
			"normal",
		);
	});

	it("colors remaining quota by what is left in pt-BR", async () => {
		await i18n.changeLanguage("pt-BR");
		const full = renderRow(100, "remaining");
		expect(full.getByRole("progressbar", { hidden: true })).toHaveAttribute(
			"data-tone",
			"normal",
		);
		cleanup();
		const nearlyEmpty = renderRow(5, "remaining");
		expect(
			nearlyEmpty.getByRole("progressbar", { hidden: true }),
		).toHaveAttribute("data-tone", "critical");
	});

	it("announces the translated meaning in pt-BR", async () => {
		await i18n.changeLanguage("pt-BR");
		const row = renderRow(5, "remaining");
		expect(row.getByText("restante", { exact: false })).toBeInTheDocument();
	});
});
