import type { AiModel } from "@/lib/ipc/ai-models";
export const quality = (m: AiModel) =>
	m.evaluations?.artificial_analysis_intelligence_index ?? null;
export const cost = (m: AiModel) =>
	m.artificial_analysis_intelligence_index_cost?.cost_per_task?.total_cost ??
	null;
export const speed = (m: AiModel) =>
	m.performance_v3?.mean_output_tokens_per_second ?? null;
