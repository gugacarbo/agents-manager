import {
	NO_BOTTLENECK,
	type PreviewBottleneck,
} from "@/lib/ipc/quota-icon-plan-from-usage";

type ProviderId = "claude" | "codex" | "platon" | "meta" | "openrouter";

export interface ProviderPreview {
	id: ProviderId;
	title: string;
	/** Named limit windows and their role in the gauge (outer ring / inner fill). */
	windows: readonly { name: string; role: "ring" | "fill" }[];
	variants: readonly {
		id: string;
		primary: number | null;
		secondary: number | null;
		bottleneck: PreviewBottleneck;
	}[];
}

const CLAUDE_BOTTLENECK: PreviewBottleneck = {
	kind: "secondaryCeiling",
	remainingPct: 15,
};

const std = [
	{ id: "empty", primary: 0, secondary: 0, bottleneck: NO_BOTTLENECK },
	{ id: "normal", primary: 50, secondary: 30, bottleneck: NO_BOTTLENECK },
	{ id: "warning", primary: 60, secondary: 80, bottleneck: NO_BOTTLENECK },
	{ id: "critical", primary: 85, secondary: 95, bottleneck: NO_BOTTLENECK },
	{
		id: "offline",
		primary: null,
		secondary: null,
		bottleneck: NO_BOTTLENECK,
	},
] as const;

const dual: readonly { name: string; role: "ring" | "fill" }[] = [
	{ name: "5h", role: "ring" },
	{ name: "7d", role: "fill" },
];

export const PROVIDER_PREVIEWS: readonly ProviderPreview[] = [
	{
		id: "claude",
		title: "Claude",
		windows: dual,
		variants: [
			...std.slice(0, 4),
			{
				id: "bottleneck",
				primary: 35,
				secondary: 92,
				bottleneck: CLAUDE_BOTTLENECK,
			},
			std[4],
		],
	},
	{ id: "codex", title: "Codex", windows: dual, variants: std },
	{
		id: "platon",
		title: "Platon",
		windows: [
			{ name: "Auto", role: "ring" },
			{ name: "Named", role: "fill" },
		],
		variants: std,
	},
	{ id: "meta", title: "Meta", windows: dual, variants: std },
	{
		id: "openrouter",
		title: "OpenRouter",
		windows: [{ name: "Limit", role: "ring" }],
		variants: [
			{ id: "empty", primary: 0, secondary: null, bottleneck: NO_BOTTLENECK },
			{ id: "normal", primary: 50, secondary: null, bottleneck: NO_BOTTLENECK },
			{
				id: "critical",
				primary: 90,
				secondary: null,
				bottleneck: NO_BOTTLENECK,
			},
			{
				id: "offline",
				primary: null,
				secondary: null,
				bottleneck: NO_BOTTLENECK,
			},
		],
	},
];

/** Threshold legend shared by every provider (mirrors the Rust plan tiers). */
export const LEGEND: readonly {
	id: "normal" | "warning" | "critical";
	dotClass: string;
}[] = [
	{ id: "normal", dotClass: "bg-success-foreground" },
	{ id: "warning", dotClass: "bg-primary" },
	{ id: "critical", dotClass: "bg-destructive" },
];

/** Visual tier of a used-percent value, mirroring the gauge tones. */
export function tierOf(
	used: number | null,
): "normal" | "warning" | "critical" | null {
	if (used === null) return null;
	if (used >= 90) return "critical";
	if (used >= 75) return "warning";
	return "normal";
}

export const TIER_TEXT_CLASS: Record<
	"normal" | "warning" | "critical",
	string
> = {
	normal: "text-success-foreground",
	warning: "text-primary",
	critical: "text-destructive",
};
