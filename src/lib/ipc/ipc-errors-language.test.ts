import { afterEach, describe, expect, it } from "vitest";
import { i18n } from "@/lib/i18n";
import { errorCode, formatCoreErrorMessage } from "./ipc-errors";

afterEach(() => i18n.changeLanguage("en"));

describe("error messages", () => {
	it("follow the current language and still map back to their code", async () => {
		await i18n.changeLanguage("pt-BR");
		const message = formatCoreErrorMessage("ExternalConflict") as string;

		expect(message).toBe("O arquivo foi alterado externamente.");
		expect(errorCode(new Error(message))).toBe("ExternalConflict");
		expect(formatCoreErrorMessage({ IoError: { message: "x" } })).toBe(
			"Erro de E/S: x",
		);
	});
});
