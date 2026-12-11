import { z } from "zod";
import type {
	QuotaIconPlan,
	QuotaTone,
	QuotaTrackTone,
} from "@/bindings/tauri";

export type { QuotaIconPlan, QuotaTone, QuotaTrackTone };

const quotaToneSchema = z.enum([
	"normal",
	"warning",
	"critical",
	"offline",
]) satisfies z.ZodType<QuotaTone>;

const quotaTrackToneSchema = z.enum([
	"neutral",
	"warning",
	"critical",
	"bottleneck",
	"offline",
]) satisfies z.ZodType<QuotaTrackTone>;

export const quotaIconPlanSchema = z.object({
	outerPct: z.number().nullable(),
	outerTone: quotaToneSchema,
	outerTrackTone: quotaTrackToneSchema,
	innerPct: z.number().nullable(),
	innerTone: quotaToneSchema,
	innerTrackTone: quotaTrackToneSchema,
	showExclamation: z.boolean(),
	offline: z.boolean(),
}) satisfies z.ZodType<QuotaIconPlan>;
