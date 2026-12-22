import { describe, expect, it } from "vitest";
import { parseAiModelCatalog } from "@/lib/ipc/ai-models";
import { modelFamilyKey } from "./model-families";

describe("modelFamilyKey", () => {
	const model = (name: string, creator = "Provider") => ({
		id: name,
		name,
		model_creator: { name: creator },
	});

	it("connects known effort levels for the same model and settings", () => {
		expect(modelFamilyKey(model("Model (High, Default Fallback)"))).toBe(
			modelFamilyKey(model("Model (Low, Default Fallback)")),
		);
	});

	it("keeps distinct providers, prompt settings and models separate", () => {
		const key = modelFamilyKey(model("Model (High, Default Fallback)"));
		expect(key).not.toBe(modelFamilyKey(model("Model (Low, Other Prompt)")));
		expect(key).not.toBe(
			modelFamilyKey(model("Model (Low, Default Fallback)", "Other")),
		);
		expect(key).not.toBe(
			modelFamilyKey(model("Other (Low, Default Fallback)")),
		);
	});

	it("does not infer effort from arbitrary suffixes or missing creators", () => {
		expect(modelFamilyKey(model("Model (Preview)"))).toBeNull();
		expect(modelFamilyKey({ id: "1", name: "Model (High)" })).toBeNull();
		expect(modelFamilyKey(model("Model"))).toBeNull();
	});
});

describe("parseAiModelCatalog", () => {
	it("accepts valid cached models with v3 speed", () => {
		const catalog = {
			updated: "2026-12-22T12:00:00.000Z",
			models: [
				{
					id: "1",
					name: "Model",
					performance_v3: { mean_output_tokens_per_second: 62 },
				},
			],
		};
		expect(parseAiModelCatalog(catalog)).toEqual(catalog);
	});

	it("rejects invalid dates and malformed models", () => {
		expect(
			parseAiModelCatalog({ updated: "not a date", models: [] }),
		).toBeNull();
		expect(
			parseAiModelCatalog({ updated: "2026-12-22T12:00:00Z", models: [{}] }),
		).toBeNull();
	});
});
