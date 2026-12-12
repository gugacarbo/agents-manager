import {
	DEFAULT_QUOTA_THRESHOLDS,
	NO_BOTTLENECK,
	type PreviewBottleneck,
	primaryWindow,
	type QuotaThresholds,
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

/**
 * Visual tier of one window's used-percent value, mirroring the gauge tones
 * for that window (`"ring"` = outer/short, `"fill"` = inner/long).
 */
export function tierOf(
	used: number | null,
	window: "ring" | "fill",
	thresholds?: QuotaThresholds,
): "normal" | "warning" | "critical" | null {
	if (used === null) return null;
	const t = thresholds ?? DEFAULT_QUOTA_THRESHOLDS;
	const warningPct = window === "ring" ? t.ringWarningPct : t.fillWarningPct;
	const criticalPct = window === "ring" ? t.ringCriticalPct : t.fillCriticalPct;
	if (used >= criticalPct) return "critical";
	if (used >= warningPct) return "warning";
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
	thresholds?: QuotaThresholds,
) {
	return planForValues(
		provider,
		variant.primary,
		variant.secondary,
		variant.bottleneck,
		thresholds,
	);
}

/** Builds the gauge plan for arbitrary slider values (playground). */
export function planForValues(
	provider: ProviderPreview,
	primary: number | null,
	secondary: number | null,
	bottleneck: PreviewBottleneck,
	thresholds?: QuotaThresholds,
) {
	if (provider.id === "claude") {
		return quotaIconPlanFromUsage(
			primary,
			secondary,
			bottleneck.kind === "secondaryCeiling",
			thresholds,
		);
	}
	return quotaIconPlanFromWindows(
		[primaryWindow(primary), secondaryWindow(secondary)],
		bottleneck,
		thresholds,
	);
}
