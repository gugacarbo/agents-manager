import { z } from "zod";
import type { AgentSummary as AgentSummaryBinding } from "@/bindings/tauri";

export const agentKindSchema = z.enum(["claude-code", "codex", "antigravity"]);

const agentDetectionSchema = z.discriminatedUnion("status", [
	z.object({ status: z.literal("detected"), path: z.string().min(1) }).strict(),
	z.object({ status: z.literal("missing") }).strict(),
	z
		.object({ status: z.literal("unavailable"), reason: z.string().min(1) })
		.strict(),
]);

export const agentSummarySchema = z.object({
	kind: agentKindSchema,
	name: z.string().min(1),
	detection: agentDetectionSchema,
}) satisfies z.ZodType<AgentSummaryBinding>;

export type AgentSummary = z.infer<typeof agentSummarySchema>;
