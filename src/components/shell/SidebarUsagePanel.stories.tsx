import type { Meta, StoryObj } from "@storybook/react-vite";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { type ReactNode, useEffect } from "react";
import { TooltipProvider } from "@/components/ui/tooltip";
import { SidebarAccountUsage } from "@/components/widgets/SidebarAccountUsage";
import { setSystemMonitorCollapsed } from "@/lib/hooks/system-monitor-preferences";
import type { SystemMetricsSnapshot } from "@/lib/ipc/system-monitor-schema";
import { SidebarUsagePanel } from "./SidebarUsagePanel";

const sampleSnapshot: SystemMetricsSnapshot = {
	cpu: {
		usagePercent: 34.8,
		coreCount: 16,
		loadAvg1m: 1.42,
		loadAvg5m: 1.18,
		loadAvg15m: 0.96,
	},
	ram: {
		usedBytes: 18.4 * 1024 ** 3,
		totalBytes: 32 * 1024 ** 3,
		usagePercent: 57.5,
	},
	swap: {
		usedBytes: 1.2 * 1024 ** 3,
		totalBytes: 8 * 1024 ** 3,
		usagePercent: 15,
	},
	gpu: {
		name: "AMD Graphics",
		usagePercent: 22,
		vramUsedBytes: 3.1 * 1024 ** 3,
		vramTotalBytes: 16 * 1024 ** 3,
		temperatureCelsius: 54,
	},
	network: {
		rxBytesPerSec: 1.4 * 1024 ** 2,
		txBytesPerSec: 320 * 1024,
	},
	storage: {
		usedBytes: 412 * 1024 ** 3,
		totalBytes: 950 * 1024 ** 3,
		usagePercent: 43.4,
		readBytesPerSec: 12.5 * 1024 ** 2,
		writeBytesPerSec: 4.1 * 1024 ** 2,
	},
	power: {
		totalWatts: 46.2,
		sources: [
			{ label: "amdgpu", watts: 28.4 },
			{ label: "BAT0", watts: 17.8 },
		],
	},
};

function LightTheme({ children }: { children: ReactNode }) {
	useEffect(() => {
		const root = document.documentElement;
		const hadDark = root.classList.contains("dark");
		root.classList.remove("dark");
		return () => {
			if (hadDark) root.classList.add("dark");
		};
	}, []);
	return <>{children}</>;
}

function CollapsedPreference({ children }: { children: ReactNode }) {
	useEffect(() => {
		setSystemMonitorCollapsed(true);
		return () => setSystemMonitorCollapsed(false);
	}, []);
	return <>{children}</>;
}

function StoryProviders({ children }: { children: ReactNode }) {
	const queryClient = new QueryClient({
		defaultOptions: {
			queries: {
				retry: false,
				staleTime: Number.POSITIVE_INFINITY,
			},
		},
	});
	return (
		<QueryClientProvider client={queryClient}>
			<TooltipProvider>{children}</TooltipProvider>
		</QueryClientProvider>
	);
}

function accounts(compact: boolean) {
	return (
		<section className="px-2 py-1">
			<SidebarAccountUsage
				name="Personal"
				detail="Claude"
				status="active"
				compact={compact}
				windows={[
					{ label: "5h", value: 42, tone: "normal" },
					{ label: "7d", value: 81, tone: "warning" },
				]}
				gauge={{
					label: "5h 42% used, 7d 81% used",
					plan: {
						outerPct: 42,
						outerTone: "normal",
						outerTrackTone: "neutral",
						innerPct: 81,
						innerTone: "warning",
						innerTrackTone: "neutral",
						showExclamation: false,
						offline: false,
					},
				}}
			/>
		</section>
	);
}

const meta: Meta<typeof SidebarUsagePanel> = {
	title: "Components/SidebarUsagePanel",
	component: SidebarUsagePanel,
	decorators: [
		(Story) => (
			<StoryProviders>
				<div className="w-54 bg-sidebar text-foreground">
					<Story />
				</div>
			</StoryProviders>
		),
	],
	args: {
		accounts,
		monitor: {
			enabled: true,
			initialData: sampleSnapshot,
			fetchMetrics: async () => sampleSnapshot,
		},
	},
};

export default meta;
type Story = StoryObj<typeof SidebarUsagePanel>;

export const Populated: Story = {};

export const Light: Story = {
	decorators: [
		(Story) => (
			<LightTheme>
				<Story />
			</LightTheme>
		),
	],
};

export const AccountsOnly: Story = { args: { monitor: { enabled: false } } };

export const MonitorOnly: Story = { args: { accounts: undefined } };

export const Collapsed: Story = {
	decorators: [
		(Story) => (
			<CollapsedPreference>
				<Story />
			</CollapsedPreference>
		),
	],
};
