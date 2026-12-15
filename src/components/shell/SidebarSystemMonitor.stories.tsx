import type { Meta, StoryObj } from "@storybook/react-vite";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { type ReactNode, useEffect } from "react";
import { TooltipProvider } from "@/components/ui/tooltip";
import { setSystemMonitorCollapsed } from "@/lib/hooks/system-monitor-preferences";
import type { SystemMetricsSnapshot } from "@/lib/ipc/system-monitor-schema";
import { SidebarSystemMonitor } from "./SidebarSystemMonitor";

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

const meta: Meta<typeof SidebarSystemMonitor> = {
	title: "Components/SidebarSystemMonitor",
	component: SidebarSystemMonitor,
	decorators: [
		(Story) => (
			<StoryProviders>
				<div className="w-54 bg-sidebar text-foreground">
					<Story />
				</div>
			</StoryProviders>
		),
	],
};

export default meta;
type Story = StoryObj<typeof SidebarSystemMonitor>;

export const PopulatedDark: Story = {
	args: {
		enabled: true,
		initialData: sampleSnapshot,
		fetchMetrics: async () => sampleSnapshot,
	},
};

export const PopulatedLight: Story = {
	decorators: [
		(Story) => (
			<LightTheme>
				<Story />
			</LightTheme>
		),
	],
	args: {
		enabled: true,
		initialData: sampleSnapshot,
		fetchMetrics: async () => sampleSnapshot,
	},
};

export const PartialSensors: Story = {
	args: {
		enabled: true,
		initialData: {
			...sampleSnapshot,
			swap: null,
			gpu: null,
			power: null,
		},
		fetchMetrics: async () => ({
			...sampleSnapshot,
			swap: null,
			gpu: null,
			power: null,
		}),
	},
};

export const CollapsedBlock: Story = {
	name: "Collapsed block (side by side)",
	decorators: [
		(Story) => (
			<CollapsedPreference>
				<Story />
			</CollapsedPreference>
		),
	],
	args: {
		enabled: true,
		initialData: sampleSnapshot,
		fetchMetrics: async () => sampleSnapshot,
	},
};

export const CollapsedSidebar: Story = {
	decorators: [
		(Story) => (
			<div className="group/sidebar w-13 bg-sidebar" data-state="collapsed">
				<Story />
			</div>
		),
	],
	args: {
		enabled: true,
		initialData: sampleSnapshot,
		fetchMetrics: async () => sampleSnapshot,
	},
};

export const ErrorState: Story = {
	args: {
		enabled: true,
		fetchMetrics: async () => {
			throw new Error("Telemetry read failed");
		},
	},
};
