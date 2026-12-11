import type { Meta, StoryObj } from "@storybook/react-vite";
import type { QuotaIconPlan } from "@/lib/ipc/quota-icon-plan";
import { QuotaHexGauge } from "./QuotaHexGauge";

// Values mirror help-plans.ts (Rust QuotaIconPlan::from_usage thresholds) so
// the examples read exactly like the real indicator; literals stay local here
// to keep widgets free of feature imports.
const normalPlan: QuotaIconPlan = {
	outerPct: 50,
	innerPct: 33,
	outerTone: "normal",
	outerTrackTone: "neutral",
	innerTone: "normal",
	innerTrackTone: "neutral",
	showExclamation: false,
	offline: false,
};

const warningPlan: QuotaIconPlan = {
	outerPct: 80,
	innerPct: 89,
	outerTone: "warning",
	outerTrackTone: "warning",
	innerTone: "warning",
	innerTrackTone: "neutral",
	showExclamation: false,
	offline: false,
};

const criticalPlan: QuotaIconPlan = {
	outerPct: 60,
	innerPct: 89,
	outerTone: "critical",
	outerTrackTone: "critical",
	innerTone: "warning",
	innerTrackTone: "neutral",
	showExclamation: false,
	offline: false,
};

const bottleneckPlan: QuotaIconPlan = {
	outerPct: 53,
	innerPct: 0,
	outerTone: "critical",
	outerTrackTone: "bottleneck",
	innerTone: "critical",
	innerTrackTone: "bottleneck",
	showExclamation: true,
	offline: false,
};

const offlinePlan: QuotaIconPlan = {
	outerPct: 0,
	innerPct: 0,
	outerTone: "offline",
	outerTrackTone: "offline",
	innerTone: "offline",
	innerTrackTone: "offline",
	showExclamation: false,
	offline: true,
};

const meta: Meta<typeof QuotaHexGauge> = {
	title: "Components/QuotaHexGauge",
	component: QuotaHexGauge,
	args: {
		plan: normalPlan,
		label: "Quota: 50% remaining, 33% weekly remaining.",
	},
	decorators: [
		(Story) => (
			<div className="bg-popover p-2">
				<Story />
			</div>
		),
	],
};
export default meta;

export const Normal: StoryObj<typeof QuotaHexGauge> = {};

export const Warning: StoryObj<typeof QuotaHexGauge> = {
	args: {
		plan: warningPlan,
		label: "Quota warning: 80% remaining, 89% weekly remaining.",
	},
};

export const Critical: StoryObj<typeof QuotaHexGauge> = {
	args: {
		plan: criticalPlan,
		label: "Quota critical: 60% remaining, 89% weekly remaining.",
	},
};

export const Bottleneck: StoryObj<typeof QuotaHexGauge> = {
	args: {
		plan: bottleneckPlan,
		label: "Quota bottleneck: weekly budget nearly exhausted.",
	},
};

export const Offline: StoryObj<typeof QuotaHexGauge> = {
	args: {
		plan: offlinePlan,
		label: "Quota unavailable while offline.",
	},
};
