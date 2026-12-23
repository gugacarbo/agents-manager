import { describe, expect, it } from "vitest";
import { validateConfig } from "./config-validation";
import { hasJsonComments, stripJsonComments } from "./jsonc";
import { parseStructured } from "./structured";

const commented = `{
  // servers
  "mcpServers": { "a": { "command": "x", "args": ["/*", "http://h"] } } /* end */
}`;

describe("commented JSON", () => {
	it("blanks comments but not strings", () => {
		expect(JSON.parse(stripJsonComments(commented)).mcpServers.a.args).toEqual([
			"/*",
			"http://h",
		]);
		expect(hasJsonComments('{"u":"http://h"}')).toBe(false);
	});

	it("is read by the structured model", () => {
		expect(parseStructured(commented, "json").servers[0]?.command).toBe("x");
	});

	it("is valid only where comments are allowed", () => {
		expect(validateConfig(commented, "json")).not.toBeNull();
		expect(validateConfig(commented, "json", true)).toBeNull();
	});
});
