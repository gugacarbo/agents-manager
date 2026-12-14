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
			},
		},
	},
});
