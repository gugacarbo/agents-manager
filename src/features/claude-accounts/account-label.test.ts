import { describe, expect, it } from "vitest";
import { desktopAccountLabel } from "./account-label";

describe("desktopAccountLabel", () => {
	it.each([
		[
			"default",
			true,
			"Personal",
			" personal@example.test ",
			"personal@example.test (default)",
		],
		["work", false, "Work", "work@example.test", "work@example.test (work)"],
		["work", false, "Work", "   ", "Work (work)"],
		["work", false, "  ", null, "work"],
		["default", true, "Personal", null, "Personal (default)"],
	])(
		"labels %s (default: %s) with the best available identity",
		(id, is_default, display_name, email, expected) => {
			expect(
				desktopAccountLabel({
					id,
					is_default,
					state: { account: { display_name, email } },
				}),
			).toBe(expected);
		},
	);

	it("labels an unlinked default profile with its ID and default suffix", () => {
		expect(
			desktopAccountLabel({
				id: "default",
				is_default: true,
				state: { account: null },
			}),
		).toBe("default (default)");
	});
});
