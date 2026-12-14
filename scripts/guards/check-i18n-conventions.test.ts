import { describe, expect, it } from "vitest";
import {
	findI18nViolations,
	isCheckedSourceFile,
	parseCatalog,
} from "./check-i18n-conventions";

describe("check-i18n-conventions", () => {
	it("accepts t() with known keys and unchecked files", () => {
		const keys = parseCatalog({ hello: "Hello" });
		expect(
			findI18nViolations("src/App.tsx", 'const s = t("hello");', keys),
		).toEqual([]);
		expect(isCheckedSourceFile("src/bindings/tauri.ts")).toBe(false);
	});
	it("flags ternary-branch literals in JSX, attrs and label assignments", () => {
		const keys = parseCatalog({
			"settings.themeDark": "Dark",
			"settings.themeLight": "Light",
			hello: "Hello",
		});
		// (a) JSX container and visible attr ternaries.
		const jsx = findI18nViolations(
			"src/App.tsx",
			'return <div>{isDark ? "Dark" : "Light"}</div>;',
			keys,
		).filter((v) => v.rule === "jsx-text");
		expect(jsx.map((v) => v.value)).toEqual(["Dark", "Light"]);
		const attr = findI18nViolations(
			"src/App.tsx",
			'return <button aria-label={isDark ? "Dark" : "Light"} />;',
			keys,
		).filter((v) => v.rule === "attr");
		expect(attr.map((v) => v.value)).toEqual(["Dark", "Light"]);
		// (a) Ternary assigned to a label variable (feeds aria-label/title).
		const assigned = findI18nViolations(
			"src/App.tsx",
			'const label = isDark ? "Switch to light mode" : "Switch to dark mode";',
			keys,
		).filter((v) => v.rule === "assignment");
		expect(assigned.map((v) => v.value)).toEqual([
			"Switch to light mode",
			"Switch to dark mode",
		]);
		// Negatives: t() branches, the condition literal, class-name ternaries
		// and single-token proper names on label variables are not copy.
		const cleanImport =
			'import { useTranslation } from "react-i18next"; const { t } = useTranslation(); ';
		expect(
			findI18nViolations(
				"src/App.tsx",
				cleanImport +
					'return <div>{mode === "dark" ? t("settings.themeDark") : t("settings.themeLight")}</div>;',
				keys,
			),
		).toEqual([]);
		expect(
			findI18nViolations(
				"src/App.tsx",
				'const className = isDark ? "bg black text white" : "bg white"; return <div className={className}>{t("hello")}</div>;',
				keys,
			),
		).toEqual([]);
		expect(
			findI18nViolations(
				"src/App.tsx",
				'const title = provider === "codex" ? "Codex" : "Platon";',
				keys,
			),
		).toEqual([]);
	});
	it("flags template literals with visible text in toast and attrs", () => {
		const keys = parseCatalog({ hello: "Hello" });
		// (b) Template literal as toast message and as aria-label.
		const toast = findI18nViolations(
			"src/App.tsx",
			"toast.success(`Saved ${name} successfully.`);",
			keys,
		).filter((v) => v.rule === "toast");
		expect(toast.map((v) => v.value)).toEqual(["Saved successfully."]);
		const attr = findI18nViolations(
			"src/App.tsx",
			"return <button aria-label={`Remove ${name} from favorites`} />;",
			keys,
		).filter((v) => v.rule === "attr");
		expect(attr.map((v) => v.value)).toEqual(["Remove from favorites"]);
		const jsx = findI18nViolations(
			"src/App.tsx",
			"return <p>{`Loading ${name} now`}</p>;",
			keys,
		).filter((v) => v.rule === "jsx-text");
		expect(jsx.map((v) => v.value)).toEqual(["Loading now"]);
		// Negatives: interpolation-only templates and t() templates carry no
		// fixed copy of their own.
		expect(
			findI18nViolations("src/App.tsx", "toast.success(`${name}`);", keys),
		).toEqual([]);
		expect(
			findI18nViolations(
				"src/App.tsx",
				'toast.success(t("hello", { name }));',
				keys,
			),
		).toEqual([]);
	});
	it("flags conditional toast arguments but not t() conditionals", () => {
		const keys = parseCatalog({ saved: "Saved", failed: "Failed" });
		// (c) Ternary branches and `||` fallback as the toast argument.
		const ternary = findI18nViolations(
			"src/App.tsx",
			'toast.error(ok ? "Saved" : "Could not save");',
			keys,
		).filter((v) => v.rule === "toast");
		expect(ternary.map((v) => v.value)).toEqual(["Saved", "Could not save"]);
		const fallback = findI18nViolations(
			"src/App.tsx",
			'toast.error(error.message || "Could not save the changes.");',
			keys,
		).filter((v) => v.rule === "toast");
		expect(fallback.map((v) => v.value)).toEqual([
			"Could not save the changes.",
		]);
		// Negatives: t() branches (use-tray-preferences shape), plain variables
		// and formatter calls pass backend/formatted text through.
		const cleanImport =
			'import { useTranslation } from "react-i18next"; const { t } = useTranslation(); ';
		expect(
			findI18nViolations(
				"src/App.tsx",
				cleanImport +
					'toast.success(saved ? t("saved") : t("failed")); toast.error(message); toast.error(formatUpdateError(error));',
				keys,
			),
		).toEqual([]);
	});
	it("flags ?? fallbacks in toast, attrs and label assignments", () => {
		const keys = parseCatalog({ hello: "Hello", saved: "Saved" });
		// `??` must not be misparsed as a ternary `?` (the second `?` used to
		// swallow the fallback literal), with or without optional chaining.
		const toast = findI18nViolations(
			"src/App.tsx",
			'toast.error(err ?? "Could not save.");',
			keys,
		).filter((v) => v.rule === "toast");
		expect(toast.map((v) => v.value)).toEqual(["Could not save."]);
		const toastOptional = findI18nViolations(
			"src/App.tsx",
			'toast.error(user?.name ?? "Fallback name");',
			keys,
		).filter((v) => v.rule === "toast");
		expect(toastOptional.map((v) => v.value)).toEqual(["Fallback name"]);
		const attr = findI18nViolations(
			"src/App.tsx",
			'return <button aria-label={name ?? "Untitled account"} />;',
			keys,
		).filter((v) => v.rule === "attr");
		expect(attr.map((v) => v.value)).toEqual(["Untitled account"]);
		const attrOptional = findI18nViolations(
			"src/App.tsx",
			'return <button aria-label={user?.name ?? "Fallback name"} />;',
			keys,
		).filter((v) => v.rule === "attr");
		expect(attrOptional.map((v) => v.value)).toEqual(["Fallback name"]);
		const jsx = findI18nViolations(
			"src/App.tsx",
			'return <div>{selected?.name ?? "SSH environment"}</div>;',
			keys,
		).filter((v) => v.rule === "jsx-text");
		expect(jsx.map((v) => v.value)).toEqual(["SSH environment"]);
		// Phrase-valued label/title assignments (the assignment heuristic only
		// counts literals containing a space).
		const assigned = findI18nViolations(
			"src/App.tsx",
			'const errorTitle = data.errorTitle ?? "Account needs attention";',
			keys,
		).filter((v) => v.rule === "assignment");
		expect(assigned.map((v) => v.value)).toEqual(["Account needs attention"]);
		const titled = findI18nViolations(
			"src/App.tsx",
			'const title = name ?? "Untitled account";',
			keys,
		).filter((v) => v.rule === "assignment");
		expect(titled.map((v) => v.value)).toEqual(["Untitled account"]);
		// Regression: a real ternary still accuses both branches, including
		// when a branch itself carries `??`/`?.` (matchingColon must skip the
		// two-char units instead of counting a nested ternary).
		const ternary = findI18nViolations(
			"src/App.tsx",
			'toast.error(ok ? err ?? "Could not save." : "Saved");',
			keys,
		).filter((v) => v.rule === "toast");
		expect(ternary.map((v) => v.value)).toEqual(["Could not save.", "Saved"]);
		const ternaryParen = findI18nViolations(
			"src/App.tsx",
			'toast.error(err ?? (ok ? "Saved" : "Could not save"));',
			keys,
		).filter((v) => v.rule === "toast");
		expect(ternaryParen.map((v) => v.value)).toEqual([
			"Saved",
			"Could not save",
		]);
		const ternaryLabel = findI18nViolations(
			"src/App.tsx",
			'const label = user?.name ? "Switch to light mode" : "Switch to dark mode";',
			keys,
		).filter((v) => v.rule === "assignment");
		expect(ternaryLabel.map((v) => v.value)).toEqual([
			"Switch to light mode",
			"Switch to dark mode",
		]);
		// Negatives: t() after `??` and plain `||`/`&&` shapes keep working.
		const cleanImport =
			'import { useTranslation } from "react-i18next"; const { t } = useTranslation(); ';
		expect(
			findI18nViolations(
				"src/App.tsx",
				cleanImport + 'toast.error(err ?? t("saved"));',
				keys,
			),
		).toEqual([]);
		const logical = findI18nViolations(
			"src/App.tsx",
			'toast.error(err?.message || "Could not save.");',
			keys,
		).filter((v) => v.rule === "toast");
		expect(logical.map((v) => v.value)).toEqual(["Could not save."]);
	});
	it("flags JSX text in alternating/nested tags (lookahead does not skip tags)", () => {
		const keys = parseCatalog({ hello: "Hello" });
		// The trailing `<` is a lookahead: `<span>`'s `<` stays available as the
		// next match start instead of being consumed by the `<div>` match.
		const nested = findI18nViolations(
			"src/App.tsx",
			"return <div><span>Hidden copy</span></div>;",
			keys,
		).filter((v) => v.rule === "jsx-text");
		expect(nested.map((v) => v.value)).toEqual(["Hidden copy"]);
		const siblings = findI18nViolations(
			"src/App.tsx",
			"return <div><span>First copy</span><span>Second copy</span></div>;",
			keys,
		).filter((v) => v.rule === "jsx-text");
		expect(siblings.map((v) => v.value)).toEqual(["First copy", "Second copy"]);
	});
	it("flags literal description/message on PageShell, LoadingState and ErrorState", () => {
		const keys = parseCatalog({ loading: "Loading", desc: "Description" });
		// (d) Direct literals and template literals on the state shells.
		const shell = findI18nViolations(
			"src/App.tsx",
			'return <PageShell title="Projects" description="Register folders to inspect agents." />;',
			keys,
		).filter((v) => v.rule === "attr" && v.value.includes("Register"));
		expect(shell).toHaveLength(1);
		const loading = findI18nViolations(
			"src/App.tsx",
			'return <LoadingState message="Loading projects…" />;',
			keys,
		).filter((v) => v.rule === "attr");
		expect(loading.map((v) => v.value)).toEqual(["Loading projects…"]);
		const errorState = findI18nViolations(
			"src/App.tsx",
			"return <ErrorState message={`Could not load ${name}.`} />;",
			keys,
		).filter((v) => v.rule === "attr");
		expect(errorState.map((v) => v.value)).toEqual(["Could not load ."]);
		// Negatives: t()/variables on the shells, and description= on components
		// outside the scanned set, stay untouched.
		const cleanImport =
			'import { useTranslation } from "react-i18next"; const { t } = useTranslation(); ';
		expect(
			findI18nViolations(
				"src/App.tsx",
				cleanImport +
					'return <><PageShell description={t("desc")} /><LoadingState message={t("loading")} /><ErrorState message={error} /><Card description="Not scanned here" /></>;',
				keys,
			),
		).toEqual([]);
	});
	it("rejects hardcoded visible text/attrs and missing keys", () => {
		const keys = new Map([["hello", "Hello"]]);
		expect(
			findI18nViolations("src/App.tsx", "return <div>Hello</div>;", keys)
				.length,
		).toBeGreaterThan(0);
		expect(
			findI18nViolations(
				"src/App.tsx",
				'import { useTranslation } from "react-i18next"; const { t } = useTranslation(); const s = t("missing.key");',
				keys,
			).length,
		).toBeGreaterThan(0);
	});
});
