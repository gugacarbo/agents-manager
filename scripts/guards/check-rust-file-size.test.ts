import { expect, test } from "vitest";
import {
	checkRustFileSize,
	isRustSizeCheckedFile,
	MAX_RUST_FILE_LINES,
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
