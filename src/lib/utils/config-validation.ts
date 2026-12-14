import { parse } from "smol-toml";

export function validateConfig(
	content: string,
	format: "json" | "toml" | "markdown",
): string | null {
	try {
		if (format === "json") {
			const root: unknown = JSON.parse(content);
			if (typeof root !== "object" || root === null || Array.isArray(root)) {
				return "JSON root must be an object.";
			}
		}
		if (format === "toml") parse(content);
		return null;
	} catch (error) {
		return error instanceof Error ? error.message : String(error);
	}
}
