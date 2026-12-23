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
				statements: 76,
				branches: 69,
				functions: 72,
				lines: 78,
				// Per-directory floors for critical paths (not perFile). Raising these is a
				// ratchet: only increase after a green full-suite run. Floors are measured − 3 pts
				// from the full-suite run of 2026-12-23 (global: 79.43/72.81/75.14/81.19).
				"src/lib/ipc/**": {
					statements: 60,
					branches: 67,
					functions: 39,
					lines: 62,
				},
				"src/features/configs/**": {
					statements: 77,
					branches: 64,
					functions: 77,
					lines: 80,
				},
				"src/features/library/**": {
					statements: 79,
					branches: 76,
					functions: 79,
					lines: 79,
				},
				// Full-suite measurement (2026-12-23, 605 tests green): floors are measured − 3 pts.
				"src/features/agents/**": {
					statements: 81,
					branches: 80,
					functions: 87,
					lines: 81,
				},
				"src/features/coding-plans/**": {
					statements: 81,
					branches: 65,
					functions: 74,
					lines: 81,
				},
				"src/features/app-settings/**": {
					statements: 65,
					branches: 63,
					functions: 58,
					lines: 67,
				},
				"src/features/system-monitor/**": {
					statements: 87,
					branches: 79,
					functions: 81,
					lines: 87,
				},
				"src/features/claude-accounts/**": {
					statements: 89,
					branches: 71,
					functions: 87,
					lines: 91,
				},
				"src/features/openrouter-accounts/**": {
					statements: 85,
					branches: 74,
					functions: 87,
					lines: 89,
				},
			},
		},
	},
});
