import { expect, test } from "vitest";
import {
	baselineNoRaiseViolations,
	checkBaselineNotRaised,
	checkRustFileSize,
	isRustSizeCheckedFile,
	MAX_RUST_FILE_LINES,
	parseRustSizeBaseline,
} from "./check-rust-file-size";

const baseline = { "crates/core/src/big.rs": 900 };

test.each([
	["crates/core/src/lib.rs", true],
	["src-tauri/src/commands/mod.rs", true],
	["crates/core/tests/library.rs", false],
	["src-tauri/build.rs", false],
	["src/main.tsx", false],
])("isRustSizeCheckedFile(%s) = %s", (relPath, expected) => {
	expect(isRustSizeCheckedFile(relPath)).toBe(expected);
});

test("accepts files within the limit and rejects new oversized files", () => {
	expect(checkRustFileSize("a.rs", MAX_RUST_FILE_LINES, baseline)).toBeNull();
	expect(checkRustFileSize("a.rs", MAX_RUST_FILE_LINES + 1, baseline)).toMatch(
		/exceeds the 600-line limit/,
	);
});

test("baseline files may not grow, and must be ratcheted down", () => {
	const big = "crates/core/src/big.rs";
	expect(checkRustFileSize(big, 900, baseline)).toBeNull();
	expect(checkRustFileSize(big, 901, baseline)).toMatch(/baseline ceiling/);
	expect(checkRustFileSize(big, 800, baseline)).toMatch(/Lower its/);
	expect(checkRustFileSize(big, 500, baseline)).toMatch(/Remove it/);
});

test("parses ceilings from the RUST_SIZE_BASELINE source text", () => {
	const source = `export const RUST_SIZE_BASELINE = {
	"crates/core/src/a.rs": 900,
	"src-tauri/src/b.rs": 1200,
};`;
	expect(parseRustSizeBaseline(source)).toEqual({
		"crates/core/src/a.rs": 900,
		"src-tauri/src/b.rs": 1200,
	});
});

test("rejects new baseline entries and raised ceilings relative to the base", () => {
	const base = { "crates/core/src/a.rs": 900 };
	expect(checkBaselineNotRaised({ "crates/core/src/a.rs": 900 }, base)).toEqual(
		[],
	);
	expect(checkBaselineNotRaised({ "crates/core/src/a.rs": 800 }, base)).toEqual(
		[],
	);
	expect(
		checkBaselineNotRaised({ "crates/core/src/a.rs": 901 }, base)[0],
	).toMatch(/ceiling raised from 900 to 901/);
	expect(
		checkBaselineNotRaised({ "crates/core/src/new.rs": 700 }, base)[0],
	).toMatch(/new RUST_SIZE_BASELINE entry is not allowed/);
});

test("fails in CI when the base baseline cannot be read, instead of skipping", () => {
	const current = { "crates/core/src/a.rs": 900 };
	const violations = baselineNoRaiseViolations(current, null, true);
	expect(violations).toHaveLength(1);
	expect(violations[0]).toMatch(/fetch-depth: 0/);
});

test("only warns outside CI when the base baseline cannot be read", () => {
	expect(
		baselineNoRaiseViolations({ "crates/core/src/a.rs": 900 }, null, false),
	).toEqual([]);
});

test("delegates to the no-raise check when the base baseline is available", () => {
	const base = { "crates/core/src/a.rs": 900 };
	const current = { "crates/core/src/a.rs": 901 };
	expect(baselineNoRaiseViolations(current, base, true)).toEqual(
		checkBaselineNotRaised(current, base),
	);
});
