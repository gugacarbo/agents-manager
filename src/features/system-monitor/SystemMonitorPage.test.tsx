import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { i18n } from "@/lib/i18n";
import type {
	SystemMetricsHistoryPoint,
	SystemMetricsHistoryResponse,
	SystemMonitorStorageInfo,
} from "@/lib/ipc/system-monitor-schema";
import { SystemMonitorPage } from "./SystemMonitorPage";

const { toastMocks } = vi.hoisted(() => ({
	toastMocks: { success: vi.fn(), error: vi.fn() },
}));

vi.mock("sonner", () => ({ toast: toastMocks }));

vi.mock("@/lib/ipc/system-monitor", () => ({
	getSystemMetricsHistory: vi.fn(),
	getSystemMonitorStorageInfo: vi.fn(),
	setSystemMonitorRetention: vi.fn(),
	clearSystemMonitorHistory: vi.fn(),
	getSystemMonitorEnabled: vi.fn(async () => true),
	saveSystemMonitorEnabled: vi.fn(async (enabled: boolean) => enabled),
	migrateSystemMonitorEnabled: vi.fn(async (enabled: boolean) => enabled),
	listenSystemMonitorEnabledChanged: vi.fn(async () => () => {}),
}));

const BASE_POINT: SystemMetricsHistoryPoint = {
	timestampMs: 1_765_800_000_000,
	cpuPercent: 42.5,
	ramPercent: 61.2,
	ramUsedBytes: 9_800_000_000,
	ramTotalBytes: 16_000_000_000,
	swapPercent: 12.0,
	swapUsedBytes: 512_000_000,
	swapTotalBytes: 4_000_000_000,
	gpuPercent: 25.0,
	gpuVramUsedBytes: 2_000_000_000,
	gpuVramTotalBytes: 8_000_000_000,
	gpuTempCelsius: 58,
	netRxBytesPerSec: 1_500_000,
	netTxBytesPerSec: 250_000,
	storagePercent: 48.0,
	storageUsedBytes: 240_000_000_000,
	storageTotalBytes: 500_000_000_000,
	storageReadBytesPerSec: 4_096_000,
	storageWriteBytesPerSec: 1_024_000,
	powerWatts: 18.4,
};

const SECOND_POINT: SystemMetricsHistoryPoint = {
	...BASE_POINT,
	timestampMs: BASE_POINT.timestampMs + 5_000,
	cpuPercent: 55.0,
	ramPercent: 63.0,
};

const DEFAULT_STORAGE: SystemMonitorStorageInfo = {
	sampleCount: 120,
	dbSizeBytes: 65_536,
	retentionDays: 7,
	oldestTimestampMs: BASE_POINT.timestampMs,
	persistent: true,
};

function renderPage(
	overrides: Partial<{
		fetchHistory: (
			rangeSecs: number,
			maxPoints: number,
		) => Promise<SystemMetricsHistoryResponse>;
		fetchStorageInfo: () => Promise<SystemMonitorStorageInfo>;
		updateRetention: (days: number) => Promise<SystemMonitorStorageInfo>;
		clearHistory: () => Promise<SystemMonitorStorageInfo>;
	}> = {},
) {
	const fetchHistory =
		overrides.fetchHistory ??
		vi.fn(async (rangeSecs: number) => ({
			points: [BASE_POINT, SECOND_POINT],
			rangeSecs,
		}));
	const fetchStorageInfo =
		overrides.fetchStorageInfo ?? vi.fn(async () => DEFAULT_STORAGE);
	const updateRetention =
		overrides.updateRetention ??
		vi.fn(async (retentionDays: number) => ({
			...DEFAULT_STORAGE,
			retentionDays,
		}));
	const clearHistory =
		overrides.clearHistory ??
		vi.fn(async () => ({
			sampleCount: 0,
			dbSizeBytes: 4096,
			retentionDays: 7,
			oldestTimestampMs: null,
			persistent: true,
		}));

	const queryClient = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});

	const view = render(
		<QueryClientProvider client={queryClient}>
			<SystemMonitorPage
				fetchHistory={fetchHistory}
				fetchStorageInfo={fetchStorageInfo}
				updateRetention={updateRetention}
				clearHistory={clearHistory}
			/>
		</QueryClientProvider>,
	);

	return {
		...view,
		fetchHistory,
		fetchStorageInfo,
		updateRetention,
		clearHistory,
	};
}

describe("SystemMonitorPage", () => {
	beforeEach(async () => {
		toastMocks.success.mockReset();
		toastMocks.error.mockReset();
		await act(async () => {
			await i18n.changeLanguage("en");
		});
	});

	afterEach(() => {
		cleanup();
	});

	it("renders loading state while history is pending", () => {
		renderPage({
			fetchHistory: () => new Promise(() => {}),
			fetchStorageInfo: () => new Promise(() => {}),
		});

		expect(screen.getByText("Loading telemetry history…")).toBeVisible();
	});

	it("renders error state and retries when loading fails", async () => {
		const fetchHistory = vi
			.fn<
				(
					rangeSecs: number,
					maxPoints: number,
				) => Promise<SystemMetricsHistoryResponse>
			>()
			.mockRejectedValueOnce(new Error("SQLite locked"))
			.mockResolvedValueOnce({ points: [BASE_POINT], rangeSecs: 900 });

		renderPage({ fetchHistory });

		expect(
			await screen.findByText("Could not load telemetry history"),
		).toBeVisible();
		expect(screen.getByText("SQLite locked")).toBeVisible();

		const retryButton = screen.getAllByRole("button", { name: "Refresh" })[1];
		if (!retryButton) throw new Error("Expected retry Refresh button");
		fireEvent.click(retryButton);

		expect(await screen.findByText("CPU usage")).toBeVisible();
		expect(fetchHistory).toHaveBeenCalledTimes(2);
	});

	it("renders empty state when no samples exist in range", async () => {
		renderPage({
			fetchHistory: vi.fn(async (rangeSecs: number) => ({
				points: [],
				rangeSecs,
			})),
		});

		expect(await screen.findByText("No telemetry recorded yet")).toBeVisible();
		expect(
			screen.getByText(
				"Samples are recorded automatically every few seconds while the desktop app runs.",
			),
		).toBeVisible();
	});

	it("renders all 6 chart cards and sensor-unavailable fallback for null metrics", async () => {
		const pointWithoutGpuOrPower: SystemMetricsHistoryPoint = {
			...BASE_POINT,
			gpuPercent: null,
			gpuVramUsedBytes: null,
			gpuVramTotalBytes: null,
			gpuTempCelsius: null,
			powerWatts: null,
		};
		renderPage({
			fetchHistory: vi.fn(async (rangeSecs: number) => ({
				points: [pointWithoutGpuOrPower],
				rangeSecs,
			})),
		});

		expect(await screen.findByText("CPU usage")).toBeVisible();
		expect(screen.getByText("Memory & SWAP")).toBeVisible();
		expect(screen.getByText("GPU usage")).toBeVisible();
		expect(screen.getByText("Network throughput")).toBeVisible();
		expect(screen.getByText("Storage usage & I/O")).toBeVisible();
		expect(screen.getByText("Power consumption")).toBeVisible();
		// 2 chart cards + 2 KPI captions (GPU and power have no readings).
		expect(
			screen.getAllByText("No readings available in this range."),
		).toHaveLength(4);
		expect(screen.getByText("120 samples · 64 KiB")).toBeVisible();
	});

	it("exposes the latest values as the chart accessible label", async () => {
		renderPage();

		expect(await screen.findByText("CPU usage")).toBeVisible();
		expect(
			screen.getByRole("img", { name: "CPU usage: CPU: 55%" }),
		).toBeVisible();
		expect(
			screen.getByRole("img", {
				name: "Memory & SWAP: RAM: 63%, SWAP: 12%",
			}),
		).toBeVisible();
	});

	it("renders KPI strip with latest values and range maximums", async () => {
		renderPage();

		expect(await screen.findByText("CPU usage")).toBeVisible();
		expect(
			screen.queryByText(
				"Inspect historical CPU, memory, GPU, network, storage, and power telemetry.",
			),
		).toBeNull();
		expect(screen.getByText("Max: 55%")).toBeVisible();
		expect(screen.getByText("Max: 63%")).toBeVisible();
		expect(screen.getByText("Power: 18.4 W")).toBeVisible();
	});

	it("re-queries history when switching time range from 15m to 24h", async () => {
		const fetchHistory = vi.fn(async (rangeSecs: number) => ({
			points: [BASE_POINT, SECOND_POINT],
			rangeSecs,
		}));

		renderPage({ fetchHistory });

		expect(await screen.findByText("CPU usage")).toBeVisible();
		expect(fetchHistory).toHaveBeenCalledWith(900, 180);

		fireEvent.click(screen.getByRole("button", { name: "24h" }));

		await waitFor(() => {
			expect(fetchHistory).toHaveBeenCalledWith(86_400, 180);
		});
	});

	it("offers 30 days only when the retention covers it", async () => {
		renderPage();
		await screen.findByRole("button", { name: "7d" });
		expect(screen.queryByRole("button", { name: "30d" })).toBeNull();
		cleanup();

		const { fetchHistory } = renderPage({
			fetchStorageInfo: vi
				.fn()
				.mockResolvedValue({ ...DEFAULT_STORAGE, retentionDays: 30 }),
		});
		fireEvent.click(await screen.findByRole("button", { name: "30d" }));
		await waitFor(() =>
			expect(fetchHistory).toHaveBeenCalledWith(2_592_000, 180),
		);
	});

	it("shows peaks where the history is summarized", async () => {
		const point = {
			...BASE_POINT,
			peaks: {
				cpuPercent: 97,
				ramPercent: null,
				swapPercent: null,
				gpuPercent: null,
				gpuTempCelsius: null,
				netRxBytesPerSec: null,
				netTxBytesPerSec: null,
				storagePercent: null,
				storageReadBytesPerSec: null,
				storageWriteBytesPerSec: null,
				powerWatts: null,
			},
		};
		renderPage({
			fetchHistory: vi
				.fn()
				.mockResolvedValue({ points: [point], rangeSecs: 900 }),
		});

		expect(await screen.findByText(/97/)).toBeInTheDocument();
		expect(
			screen.getByText("Dotted lines: highest reading in each interval"),
		).toBeInTheDocument();
	});

	it("updates retention when selecting a different retention period", async () => {
		const updateRetention = vi.fn(async (retentionDays: number) => ({
			...DEFAULT_STORAGE,
			retentionDays,
		}));

		renderPage({ updateRetention });

		expect(await screen.findByText("CPU usage")).toBeVisible();
		const trigger = screen.getByRole("combobox", { name: "History retention" });
		fireEvent.click(trigger);

		const oneDayOption = await screen.findByRole("option", { name: "1 day" });
		fireEvent.click(oneDayOption);

		await waitFor(() => {
			expect(updateRetention).toHaveBeenCalledWith(1);
		});
		expect(toastMocks.success).toHaveBeenCalledWith(
			"History retention updated.",
		);
	});

	it("requires ConfirmDialog to clear history and handles cancel, confirm, and errors", async () => {
		const clearHistory = vi
			.fn<() => Promise<SystemMonitorStorageInfo>>()
			.mockResolvedValueOnce({
				sampleCount: 0,
				dbSizeBytes: 4096,
				retentionDays: 7,
				oldestTimestampMs: null,
				persistent: true,
			})
			.mockRejectedValueOnce(new Error("Disk write failed"));

		renderPage({ clearHistory });

		expect(await screen.findByText("CPU usage")).toBeVisible();

		// Cancel flow (case 9)
		fireEvent.click(screen.getByRole("button", { name: "Clear history" }));
		expect(await screen.findByText("Clear telemetry history?")).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
		expect(clearHistory).not.toHaveBeenCalled();

		// Confirm flow (case 8)
		fireEvent.click(screen.getByRole("button", { name: "Clear history" }));
		const confirmButtons = await screen.findAllByRole("button", {
			name: "Clear history",
		});
		const confirmAction = confirmButtons.at(-1);
		if (!confirmAction)
			throw new Error("Expected ConfirmDialog confirm button");
		fireEvent.click(confirmAction);

		await waitFor(() => {
			expect(clearHistory).toHaveBeenCalledTimes(1);
		});
		expect(toastMocks.success).toHaveBeenCalledWith(
			"Telemetry history cleared.",
		);

		// Error flow (case 10)
		fireEvent.click(screen.getByRole("button", { name: "Clear history" }));
		const retryConfirmButtons = await screen.findAllByRole("button", {
			name: "Clear history",
		});
		const retryConfirmAction = retryConfirmButtons.at(-1);
		if (!retryConfirmAction)
			throw new Error("Expected ConfirmDialog confirm button");
		fireEvent.click(retryConfirmAction);

		await waitFor(() => {
			expect(clearHistory).toHaveBeenCalledTimes(2);
		});
		expect(toastMocks.error).toHaveBeenCalledWith("Disk write failed");
	});

	it("updates page and chart titles when switching language to pt-BR", async () => {
		renderPage();

		expect(screen.getByText("System monitor")).toBeVisible();
		expect(await screen.findByText("CPU usage")).toBeVisible();

		await act(async () => {
			await i18n.changeLanguage("pt-BR");
		});

		expect(await screen.findByText("Monitor do sistema")).toBeVisible();
		expect(screen.getByText("Uso de CPU")).toBeVisible();
		expect(screen.getByText("Memória e SWAP")).toBeVisible();
		expect(screen.getByText("Uso de GPU")).toBeVisible();
		expect(screen.getByText("Tráfego de rede")).toBeVisible();
		expect(screen.getByText("Armazenamento e I/O")).toBeVisible();
		expect(screen.getByText("Consumo de energia")).toBeVisible();
	});
});
