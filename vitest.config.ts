import { fileURLToPath, URL } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
	plugins: [react()],
	resolve: {
		alias: {
			"@": fileURLToPath(new URL("./src", import.meta.url)),
		},
	},
	test: {
		environment: "jsdom",
		testTimeout: 10_000,
		setupFiles: ["./src/test/setup.ts"],
		include: ["src/**/*.test.{ts,tsx}", "scripts/**/*.test.ts"],
		exclude: ["tests/e2e/**", "node_modules/**"],
		coverage: {
			provider: "v8",
			reporter: ["text", "text-summary", "lcov", "json-summary"],
			reportsDirectory: ".artifacts/coverage",
			include: ["src/**/*.{ts,tsx}"],
			exclude: [
				"src/bindings/**",
				"src/test/**",
				"src/**/*.test.{ts,tsx}",
				"src/**/*.stories.{ts,tsx}",
				"src/main.tsx",
				"src/vite-env.d.ts",
				"src/components/ui/**",
			],
			thresholds: {
				statements: 74,
				branches: 68,
				functions: 69,
				lines: 75,
				// Per-directory floors for critical paths (conservative vs.
				// measured subset runs; not perFile). Raising these is a
				// ratchet: only increase after a green full-suite run.
				"src/lib/ipc/**": {
					statements: 28,
					branches: 20,
					functions: 12,
					lines: 28,
				},
				"src/features/configs/**": {
					statements: 65,
					branches: 50,
					functions: 60,
					lines: 65,
				},
				"src/features/library/**": {
					statements: 64,
					branches: 60,
					functions: 60,
					lines: 64,
				},
				// Measured full-suite subset (2026-12-15, 488 tests green):
				// agents 84.21/83.54/90.9/84.21, coding-plans
				// 85.3/67.25/78.65/85.49, app-settings 66.76/66.01/59.48/68.73,
				// system-monitor 85.29/77.9/75/87.23, claude-accounts
				// 93.47/75.28/92.85/95.14, openrouter-accounts
				// 88.88/77.17/90.19/92.74. Floors are measured − ~5pts.
				"src/features/agents/**": {
					statements: 79,
					branches: 78,
					functions: 85,
					lines: 79,
				},
				"src/features/coding-plans/**": {
					statements: 80,
					branches: 62,
					functions: 73,
					lines: 80,
				},
				"src/features/app-settings/**": {
					statements: 61,
					branches: 61,
					functions: 54,
					lines: 63,
				},
				"src/features/system-monitor/**": {
					statements: 80,
					branches: 72,
					functions: 70,
					lines: 82,
				},
				"src/features/claude-accounts/**": {
					statements: 88,
					branches: 70,
					functions: 87,
					lines: 90,
				},
				"src/features/openrouter-accounts/**": {
					statements: 83,
					branches: 72,
					functions: 85,
					lines: 87,
				},
			},
		},
	},
});
