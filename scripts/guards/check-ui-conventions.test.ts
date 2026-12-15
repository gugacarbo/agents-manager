import { describe, expect, it } from "vitest";
import {
	findUiConventionViolations,
	isUiConventionsCheckedFile,
} from "./check-ui-conventions";

describe("check-ui-conventions", () => {
	it("accepts PageShell pages with compliant props and non-Pages without it", () => {
		expect(isUiConventionsCheckedFile("src/features/x/Page.tsx")).toBe(true);
		expect(
			findUiConventionViolations(
				"src/features/x/Page.tsx",
				'<PageShell title="x" />',
			),
		).toEqual([]);
		expect(
			findUiConventionViolations("src/features/x/Widget.tsx", "<div />"),
		).toEqual([]);
	});
	const catalogs = {
		en: {
			demo: {
				shortTitle: "Short",
				longTitle: "One two three four",
				shortDescription: "Short description.",
				// Short in en, but over the 110-char budget in pt-BR.
				longDescription: "Short in English.",
				interpolatedTitle: "{{agent}} · {{scope}}",
				// Raw length > 110, but <= 110 once {{path}} is removed.
				interpolatedDescription: `${"x".repeat(100)} {{path}}`,
			},
		},
		"pt-BR": {
			demo: {
				shortTitle: "Curto",
				longTitle: "Um dois três quatro",
				shortDescription: "Descrição curta.",
				longDescription: "y".repeat(121),
				interpolatedTitle: "{{agent}} · {{scope}}",
				interpolatedDescription: `${"y".repeat(100)} {{path}}`,
			},
		},
	};

	it("rejects a long description resolved via t() in pt-BR", () => {
		const violations = findUiConventionViolations(
			"src/features/x/Page.tsx",
			'<PageShell title={t("demo.shortTitle")} description={t("demo.longDescription")} />',
			catalogs,
		);
		expect(violations.length).toBeGreaterThan(0);
		expect(violations.some((v) => v.includes("pt-BR"))).toBe(true);
	});

	it("rejects a long title resolved via t()", () => {
		const violations = findUiConventionViolations(
			"src/features/x/Page.tsx",
			'<PageShell title={t("demo.longTitle")} />',
			catalogs,
		);
		expect(violations.length).toBeGreaterThan(0);
		expect(violations.some((v) => v.includes("title"))).toBe(true);
	});

	it("rejects a long static title", () => {
		expect(
			findUiConventionViolations(
				"src/features/x/Page.tsx",
				'<PageShell title="One two three four" />',
			).length,
		).toBeGreaterThan(0);
	});

	it("accepts interpolated title/description via t() with interpolations", () => {
		expect(
			findUiConventionViolations(
				"src/features/x/Page.tsx",
				'<PageShell title={t("demo.interpolatedTitle", { agent: "Claude", scope: "global" })} description={t("demo.interpolatedDescription", { path: "/tmp/some/very/long/path" })} />',
				catalogs,
			),
		).toEqual([]);
	});

	it("accepts short keys via t() and skips missing keys (i18n guard owns them)", () => {
		expect(
			findUiConventionViolations(
				"src/features/x/Page.tsx",
				'<PageShell title={t("demo.shortTitle")} description={t("demo.shortDescription")} />',
				catalogs,
			),
		).toEqual([]);
		expect(
			findUiConventionViolations(
				"src/features/x/Page.tsx",
				'<PageShell title={t("demo.missing")} description={t("demo.missing")} />',
				catalogs,
			),
		).toEqual([]);
	});

	it("resolves keys against the real catalogs by default", () => {
		// Real pt-BR/en copy for this key exceeds 110 chars.
		expect(
			findUiConventionViolations(
				"src/features/x/Page.tsx",
				'<PageShell description={t("settings.quota.preview.description")} />',
			).length,
		).toBeGreaterThan(0);
		// Real interpolated title "{{agent}} · {{scope}}" has 0 fixed words.
		expect(
			findUiConventionViolations(
				"src/features/x/Page.tsx",
				'<PageShell title={t("configs.agenttitle", { agent: "Claude", scope: "global" })} />',
			),
		).toEqual([]);
	});

	it("rejects *Page.tsx without PageShell and oversized descriptions", () => {
		expect(
			findUiConventionViolations("src/features/x/Page.tsx", "<div />").length,
		).toBeGreaterThan(0);
		const long = "x".repeat(200);
		expect(
			findUiConventionViolations(
				"src/features/x/Page.tsx",
				`<PageShell description="${long}" />`,
			).length,
		).toBeGreaterThan(0);
	});
});
