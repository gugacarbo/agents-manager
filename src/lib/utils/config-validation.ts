import { parse } from "smol-toml";
import { i18n } from "@/lib/i18n";

export function validateConfig(
	content: string,
	format: "json" | "toml" | "markdown",
): string | null {
	try {
		if (format === "json") {
			const root: unknown = JSON.parse(content);
			if (typeof root !== "object" || root === null || Array.isArray(root)) {
				return i18n.t("configs.jsonrootnotobject");
			}
		}
		if (format === "toml") parse(content);
		return null;
	} catch (error) {
		return error instanceof Error ? error.message : String(error);
	}
}
