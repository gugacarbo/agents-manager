import { describe, expect, it } from "vitest";
import { switcherErrorMessage } from "./claude-accounts";

describe("switcherErrorMessage", () => {
	it("uses OS-agnostic copy for keyringUnavailable", () => {
		const message = switcherErrorMessage("keyringUnavailable", "Fallback");
		expect(message).toBe(
			"Could not access the system keyring. Unlock it and try again.",
		);
		expect(message).not.toMatch(/linux|secret-tool/i);
	});
});
