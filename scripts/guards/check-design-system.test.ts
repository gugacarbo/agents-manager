import { describe, expect, it } from "vitest";
import { findDesignSystemViolations } from "./check-design-system";

const ok = `:root { --background: var(--color-neutral-50); --foreground: #111; --card: #fff; --border: #ddd; --primary: #000; --destructive: #900; }
.dark { --background: #000; --foreground: #eee; --card: #111; --border: #333; --primary: #fff; --destructive: #f66; }
@theme inline { --color-background: var(--background); }`;

describe("check-design-system", () => {
	it("accepts parity-complete token css", () => {
		expect(findDesignSystemViolations(ok)).toEqual([]);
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
