// cspell:ignore xhigh
import type { AiModel } from "@/lib/ipc/ai-models";

// Artificial Analysis commonly appends the effort and optional prompt settings
// in parentheses. Only connect variants with the same creator and settings.
const effortLevels = new Set([
	"none",
	"minimal",
	"low",
	"medium",
	"high",
	"xhigh",
	"max",
]);

export function modelFamilyKey(model: AiModel): string | null {
	const creator = model.model_creator?.name.trim().toLowerCase();
	const match = /^(.*?)\s*\(([^()]*)\)\s*$/.exec(model.name);
	if (!creator || !match?.[1] || !match[2]) return null;
	const [effort, ...settings] = match[2]
		.split(",")
		.map((part) => part.trim().toLowerCase());
	const name = match[1].trim().toLowerCase();
	if (!name || !effort || !effortLevels.has(effort)) return null;
	return JSON.stringify([creator, name, ...settings]);
}
