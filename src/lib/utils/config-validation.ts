import { parse } from "smol-toml";
import { i18n } from "@/lib/i18n";
import { stripJsonComments } from "./jsonc";

export function validateConfig(
	content: string,
	format: "json" | "toml" | "markdown",
	/** Only for a file that already has comments: they are kept, not added. */
	allowComments = false,
): string | null {
	try {
		if (format === "json") {
			const root: unknown = JSON.parse(
				allowComments ? stripJsonComments(content) : content,
			);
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
