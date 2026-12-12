import {
	NO_BOTTLENECK,
	type PreviewBottleneck,
	primaryWindow,
	quotaIconPlanFromUsage,
	quotaIconPlanFromWindows,
	secondaryWindow,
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

export type PreviewVariant = ProviderPreview["variants"][number];

const BOTTLENECK_VARIANT: PreviewVariant = {
	id: "bottleneck",
	primary: 35,
	secondary: 92,
	bottleneck: { kind: "secondaryCeiling", remainingPct: 15 },
} satisfies ProviderPreview["variants"][number];

const std = [
	{ id: "empty", primary: 0, secondary: 0, bottleneck: NO_BOTTLENECK },
	{ id: "normal", primary: 50, secondary: 30, bottleneck: NO_BOTTLENECK },
	{ id: "warning", primary: 80, secondary: 60, bottleneck: NO_BOTTLENECK },
	{ id: "critical", primary: 95, secondary: 92, bottleneck: NO_BOTTLENECK },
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

const dualVariants: ProviderPreview["variants"] = [
	...std.slice(0, 4),
	BOTTLENECK_VARIANT,
	std[4],
];

export const PROVIDER_PREVIEWS: readonly ProviderPreview[] = [
	{ id: "claude", title: "Claude", windows: dual, variants: dualVariants },
	{ id: "codex", title: "Codex", windows: dual, variants: dualVariants },
	{
		id: "platon",
		title: "Platon",
		windows: [
			{ name: "Auto", role: "ring" },
			{ name: "Named", role: "fill" },
		],
		variants: std,
	},
	{ id: "meta", title: "Meta", windows: dual, variants: dualVariants },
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

/** Visual tier of a used-percent value, mirroring the gauge tones. */
export function tierOf(
	used: number | null,
): "normal" | "warning" | "critical" | null {
	if (used === null) return null;
	if (used >= 90) return "critical";
	if (used >= 75) return "warning";
	return "normal";
}

/** Whether the provider has a 5h + 7d pair that can show the weekly bottleneck. */
export function supportsWeeklyBottleneck(provider: ProviderPreview): boolean {
	return (
		provider.id === "claude" ||
		provider.id === "codex" ||
		provider.id === "meta"
	);
}

/**
 * Variants shown for a provider: the bottleneck variant only appears when the
 * 5h+7d preference is enabled for that provider.
 */
export function visibleVariants(
	provider: ProviderPreview,
	bottleneckEnabled: boolean,
): readonly PreviewVariant[] {
	if (bottleneckEnabled) return provider.variants;
	return provider.variants.filter(
		(variant) => variant.bottleneck.kind !== "secondaryCeiling",
	);
}

/** Builds the gauge plan for one preview variant (Claude uses the usage path). */
export function variantPlan(
	provider: ProviderPreview,
	variant: PreviewVariant,
) {
	if (provider.id === "claude") {
		return quotaIconPlanFromUsage(
			variant.primary,
			variant.secondary,
			variant.bottleneck.kind === "secondaryCeiling",
		);
	}
	return quotaIconPlanFromWindows(
		[primaryWindow(variant.primary), secondaryWindow(variant.secondary)],
		variant.bottleneck,
	);
}

/** Raw used-percent per window for a variant (null when offline). */
export function variantValues(
	provider: ProviderPreview,
	variant: PreviewVariant,
): readonly { name: string; raw: number | null }[] {
	return provider.windows.map((window, index) => ({
		name: window.name,
		raw: index === 0 ? variant.primary : variant.secondary,
	}));
}
