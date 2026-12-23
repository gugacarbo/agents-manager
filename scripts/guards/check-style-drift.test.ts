import { describe, expect, it } from "vitest";
import {
	findStyleDriftViolations,
	isStyleDriftCheckedFile,
} from "./check-style-drift";

describe("check-style-drift", () => {
	it("accepts Button and semantic classes", () => {
		expect(isStyleDriftCheckedFile("src/features/x/Page.tsx")).toBe(true);
		expect(
			findStyleDriftViolations(
				"src/features/x/Page.tsx",
				'<Button className="h-9" />',
			),
		).toEqual([]);
	});
	it("rejects arbitrary values for any utility prefix, not just a prefix list", () => {
		for (const className of [
			"top-[37px]",
			"opacity-[0.5]",
			"duration-[37ms]",
			"-top-[37px]",
			"md:top-[37px]",
		]) {
			expect(
				findStyleDriftViolations(
					"src/features/x/Page.tsx",
					`<div className="${className}" />`,
				).length,
				className,
			).toBeGreaterThan(0);
		}
	});

	it("accepts variant selectors with bracketed arguments", () => {
		for (const className of [
			"data-[state=open]:bg-accent",
			"group-data-[state=collapsed]/sidebar:md:hidden",
			"md:has-[section]:flex",
			"group-has-[:focus-visible]:invisible",
			"aria-[sort=ascending]:bg-accent",
			"peer-data-[state=open]:bg-accent",
			"supports-[display:grid]:grid",
		]) {
			expect(
				findStyleDriftViolations(
					"src/features/x/Page.tsx",
					`<div className="${className}" />`,
				),
				className,
			).toEqual([]);
		}
	});

	it("allowlist is scoped: quota grid-cols and settings animate pass only in their files", () => {
		expect(
			findStyleDriftViolations(
				"src/components/patterns/AccountQuotaLayout.tsx",
				'<div className="grid grid-cols-[minmax(0,1fr)_minmax(0,auto)]" />',
			),
		).toEqual([]);
		expect(
			findStyleDriftViolations(
				"src/components/patterns/AccountQuotaLayout.tsx",
				'<div className="@2xl:grid-cols-[minmax(12rem,1fr)_minmax(0,3fr)_minmax(12rem,1fr)]" />',
			),
		).toEqual([]);
		expect(
			findStyleDriftViolations(
				"src/features/app-settings/QuotaGaugePreview.tsx",
				'<div className="grid lg:grid-cols-[minmax(0,1fr)_17rem]" />',
			),
		).toEqual([]);
		expect(
			findStyleDriftViolations(
				"src/features/app-settings/AppPreferencesMenu.tsx",
				'<div className="motion-safe:data-[state=open]:animate-[settings-dialog-open_160ms_ease-out]" />',
			),
		).toEqual([]);
		// Same classes outside their allowlisted files still fail.
		expect(
			findStyleDriftViolations(
				"src/features/x/Page.tsx",
				'<div className="grid grid-cols-[minmax(0,1fr)_minmax(0,auto)]" />',
			).length,
		).toBeGreaterThan(0);
		expect(
			findStyleDriftViolations(
				"src/features/x/Page.tsx",
				'<div className="animate-[settings-dialog-open_160ms_ease-out]" />',
			).length,
		).toBeGreaterThan(0);
	});

	it("rejects arbitrary properties, var shorthand and arbitrary opacity", () => {
		for (const className of [
			"[mask-type:luminance]",
			"[--foo:bar]",
			"bg-(--brand)",
			"bg-red-500/[0.37]",
		]) {
			expect(
				findStyleDriftViolations(
					"src/features/x/Page.tsx",
					`<div className="${className}" />`,
				).length,
				className,
			).toBeGreaterThan(0);
		}
		// Legitimate pontual uses stay allowed only in their files.
		expect(
			findStyleDriftViolations(
				"src/components/patterns/ErrorState.tsx",
				'<div className="[overflow-wrap:anywhere]" />',
			),
		).toEqual([]);
		expect(
			findStyleDriftViolations(
				"src/components/shell/DesktopTitleBar.tsx",
				'<header className="min-h-(--title-bar-height)" />',
			),
		).toEqual([]);
	});

	it("accepts nth/in/not variant selectors", () => {
		for (const className of [
			"nth-[3]:bg-accent",
			"in-[.foo]:bg-accent",
			"not-[.foo]:bg-accent",
		]) {
			expect(
				findStyleDriftViolations(
					"src/features/x/Page.tsx",
					`<div className="${className}" />`,
				),
				className,
			).toEqual([]);
		}
	});

	it("rejects inline style, arbitrary values and raw button", () => {
		expect(
			findStyleDriftViolations(
				"src/features/x/Page.tsx",
				"<div style={{ margin: 1 }} />",
			).length,
		).toBeGreaterThan(0);
		expect(
			findStyleDriftViolations(
				"src/features/x/Page.tsx",
				'<div className="w-[37px]" />',
			).length,
		).toBeGreaterThan(0);
		expect(
			findStyleDriftViolations("src/features/x/Page.tsx", "<button>x</button>")
				.length,
		).toBeGreaterThan(0);
	});
	it.each([
		["variable", "<div style={s} />"],
		["nested object", "<div style={ {margin: 1} } />"],
		["split across lines", "<div style={\n  {margin: 1}\n} />"],
	])("rejects inline style with a %s value", (_label, source) => {
		expect(
			findStyleDriftViolations("src/features/x/Page.tsx", source).length,
		).toBeGreaterThan(0);
	});
	it("reports the line of a multi-line inline style", () => {
		const violations = findStyleDriftViolations(
			"src/features/x/Page.tsx",
			"const a = 1;\n<div\n  style={s}\n/>",
		);
		expect(violations[0]).toMatch(/Page\.tsx:3: inline style/);
	});
});
