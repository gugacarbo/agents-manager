import { z } from "zod";
import { commands } from "@/bindings/tauri";

const modelSchema = z.object({
	id: z.string(),
	name: z.string(),
	slug: z.string().optional(),
	release_date: z.string().date().nullish(),
	model_creator: z.object({ name: z.string() }).nullish(),
	evaluations: z
		.object({ artificial_analysis_intelligence_index: z.number().nullish() })
		.nullish(),
	pricing: z
		.object({
			price_1m_input_tokens: z.number().nullish(),
			price_1m_output_tokens: z.number().nullish(),
		})
		.nullish(),
	performance_v3: z
		.object({ mean_output_tokens_per_second: z.number().nullish() })
		.nullish(),
	artificial_analysis_intelligence_index_cost: z
		.object({
			cost_per_task: z.object({ total_cost: z.number().nullish() }).nullish(),
		})
		.nullish(),
});
export type AiModel = z.infer<typeof modelSchema>;
export async function fetchAiModels(): Promise<AiModel[]> {
	const raw = await commands.fetchAiModels();
	return z.array(modelSchema).parse(JSON.parse(raw));
}

const aiModelCatalogSchema = z.object({
	models: z.array(modelSchema),
	updated: z.string().datetime({ offset: true }),
});
export type AiModelCatalog = z.infer<typeof aiModelCatalogSchema>;

export function parseAiModelCatalog(value: unknown): AiModelCatalog | null {
	const result = aiModelCatalogSchema.safeParse(value);
	return result.success ? result.data : null;
}

export const aiKeyConfigured = () => commands.aiKeyConfigured();
export const saveAiKey = (key: string) => commands.saveAiKey(key);
