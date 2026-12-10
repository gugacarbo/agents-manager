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
			},
		},
	},
});
