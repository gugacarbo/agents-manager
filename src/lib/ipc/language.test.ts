import { beforeEach, describe, expect, it, vi } from "vitest";
import { i18n } from "@/lib/i18n";
import { startNativeLanguageSync } from "./language";

const setNativeLanguage = vi.hoisted(() => vi.fn(async () => null));
vi.mock("@/bindings/tauri", () => ({ commands: { setNativeLanguage } }));
vi.mock("./agents", () => ({ isTauriRuntime: () => true }));

describe("startNativeLanguageSync", () => {
	beforeEach(async () => {
		setNativeLanguage.mockClear();
		await i18n.changeLanguage("en");
	});

	it("reports the current language and every change to the backend", async () => {
		startNativeLanguageSync(i18n);
		expect(setNativeLanguage).toHaveBeenLastCalledWith("en");

		await i18n.changeLanguage("pt-BR");
		expect(setNativeLanguage).toHaveBeenLastCalledWith("pt-BR");
		await i18n.changeLanguage("en");
	});
});
