import type { Meta, StoryObj } from "@storybook/react-vite";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { TooltipProvider } from "@/components/ui/tooltip";
import type {
	SystemMetricsHistoryPoint,
	SystemMonitorStorageInfo,
} from "@/lib/ipc/system-monitor-schema";
import { SystemMonitorPage } from "./SystemMonitorPage";

const START_TS = 1_765_800_000_000;

function spike(index: number, base: number, peaks: number[]): number {
	const peak = peaks[index % peaks.length] ?? base;
	return index % 7 === 3 ? peak : base + ((index * 7) % 11);
}

const SAMPLE_POINTS: SystemMetricsHistoryPoint[] = Array.from(
	{ length: 60 },
	(_, index) => ({
		timestampMs: START_TS + index * 15_000,
		cpuPercent: spike(index, 18, [12, 96, 34, 88]),
		ramPercent: 52 + (index % 9),
		ramUsedBytes: 8_400_000_000,
		ramTotalBytes: 16_000_000_000,
		swapPercent: 8 + (index % 5),
		swapUsedBytes: 320_000_000,
		swapTotalBytes: 4_000_000_000,
		gpuPercent: spike(index, 6, [97, 44, 81]),
		gpuVramUsedBytes: 2_000_000_000,
		gpuVramTotalBytes: 8_000_000_000,
		gpuTempCelsius: 55,
		netRxBytesPerSec: spike(index, 300_000, [4_500_000, 2_100_000]),
		netTxBytesPerSec: spike(index, 80_000, [900_000, 420_000]),
		storagePercent: 48,
		storageUsedBytes: 240_000_000_000,
		storageTotalBytes: 500_000_000_000,
		storageReadBytesPerSec: 4_096_000,
		storageWriteBytesPerSec: 1_024_000,
		powerWatts: 18 + (index % 6),
	}),
);

const STORAGE_INFO: SystemMonitorStorageInfo = {
	sampleCount: 1136,
	dbSizeBytes: 4_300_000,
	retentionDays: 30,
	oldestTimestampMs: START_TS,
	persistent: true,
};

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

const meta: Meta<typeof SystemMonitorPage> = {
	title: "Features/System monitor",
	component: SystemMonitorPage,
	decorators: [
		(Story) => (
			<StoryProviders>
				<Story />
			</StoryProviders>
		),
	],
	args: {
		fetchHistory: async (rangeSecs) => ({
			points: SAMPLE_POINTS,
			rangeSecs,
		}),
		fetchStorageInfo: async () => STORAGE_INFO,
		updateRetention: async (retentionDays) => ({
			...STORAGE_INFO,
			retentionDays,
		}),
		clearHistory: async () => ({
			...STORAGE_INFO,
			sampleCount: 0,
			dbSizeBytes: 4096,
		}),
	},
};

export default meta;
type Story = StoryObj<typeof SystemMonitorPage>;

export const Populated: Story = {};

export const Empty: Story = {
	args: {
		fetchHistory: async (rangeSecs) => ({ points: [], rangeSecs }),
	},
};

export const ErrorState: Story = {
	args: {
		fetchHistory: async () => {
			throw new Error("Telemetry read failed");
		},
	},
};

export const SensorUnavailable: Story = {
	args: {
		fetchHistory: async (rangeSecs) => ({
			points: SAMPLE_POINTS.map((point) => ({
				...point,
				gpuPercent: null,
				gpuTempCelsius: null,
				powerWatts: null,
			})),
			rangeSecs,
		}),
	},
};
