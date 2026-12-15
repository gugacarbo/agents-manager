import { describe, expect, it } from "vitest";
import {
	findDesignSystemViolations,
	MAX_CSS_LINES,
} from "./check-design-system";

const ok = `:root { --background: var(--color-neutral-50); --foreground: #111; --card: #fff; --border: #ddd; --primary: #000; --destructive: #900; }
.dark { --background: #000; --foreground: #eee; --card: #111; --border: #333; --primary: #fff; --destructive: #f66; }
@theme inline { --color-background: var(--background); }`;

describe("check-design-system", () => {
	it("accepts parity-complete token css", () => {
		expect(findDesignSystemViolations(ok)).toEqual([]);
	});
	it("pins the css line ceiling at 180", () => {
		// Raising the ceiling is a conscious decision (single-file CSS);
		// this guards against silently drifting it up.
		expect(MAX_CSS_LINES).toBe(180);
	});
	it("rejects css over the line limit", () => {
		const padded = `${ok}\n${"/* pad */\n".repeat(MAX_CSS_LINES)}`;
		expect(
			findDesignSystemViolations(padded).some((v) =>
				v.includes(`${MAX_CSS_LINES}-line limit`),
			),
		).toBe(true);
	});
	it("rejects missing tokens and hardcoded colors outside root/dark", () => {
		expect(findDesignSystemViolations(":root {}").length).toBeGreaterThan(0);
		const bad = ok + "\n.foo { color: #ff0000; }";
		expect(
			findDesignSystemViolations(bad).some((v) =>
				v.includes("hardcoded color"),
			),
		).toBe(true);
	});
});
