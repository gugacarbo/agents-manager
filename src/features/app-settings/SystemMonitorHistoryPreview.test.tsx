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
} from "@/lib/ipc/system-monitor-schema";
import { SystemMonitorHistoryPreview } from "./SystemMonitorHistoryPreview";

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

function renderPreview(
	fetchHistory: (
		rangeSecs: number,
		maxPoints: number,
	) => Promise<SystemMetricsHistoryResponse>,
	enabled = true,
) {
	const queryClient = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});

	return render(
		<QueryClientProvider client={queryClient}>
			<SystemMonitorHistoryPreview
				enabled={enabled}
				fetchHistory={fetchHistory}
			/>
		</QueryClientProvider>,
	);
}

describe("SystemMonitorHistoryPreview", () => {
	beforeEach(async () => {
		await act(async () => {
			await i18n.changeLanguage("en");
		});
	});

	afterEach(() => {
		cleanup();
	});

	it("renders loading state while telemetry history is pending", () => {
		renderPreview(() => new Promise(() => {}));

		expect(screen.getByText("Telemetry history")).toBeVisible();
		expect(
			screen.getByText("Preview recent resource usage charts saved in SQLite."),
		).toBeVisible();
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
			.mockRejectedValueOnce(new Error("SQLite read failed"))
			.mockResolvedValueOnce({ points: [BASE_POINT], rangeSecs: 900 });

		renderPreview(fetchHistory);

		expect(
			await screen.findByText("Could not load telemetry history"),
		).toBeVisible();
		expect(screen.getByText("SQLite read failed")).toBeVisible();

		fireEvent.click(screen.getByRole("button", { name: "Retry" }));

		expect(await screen.findByText("CPU usage")).toBeVisible();
		expect(fetchHistory).toHaveBeenCalledTimes(2);
	});

	it("renders empty state when no samples exist", async () => {
		renderPreview(
			vi.fn(async (rangeSecs: number) => ({
				points: [],
				rangeSecs,
			})),
		);

		expect(await screen.findByText("No telemetry recorded yet")).toBeVisible();
		expect(
			screen.getByText(
				"Samples are recorded automatically every few seconds while the desktop app runs.",
			),
		).toBeVisible();
	});

	it("renders history charts when populated", async () => {
		renderPreview(
			vi.fn(async (rangeSecs: number) => ({
				points: [BASE_POINT, SECOND_POINT],
				rangeSecs,
			})),
		);

		expect(await screen.findByText("CPU usage")).toBeVisible();
		expect(screen.getByText("Memory & SWAP")).toBeVisible();
		expect(screen.getByText("GPU usage")).toBeVisible();
		expect(screen.getByText("Network throughput")).toBeVisible();
		expect(screen.getByText("Storage usage & I/O")).toBeVisible();
		expect(screen.getByText("Power consumption")).toBeVisible();
	});

	it("re-queries fetchHistory with rangeSecs 86400 when changing interval from 15m to 24h", async () => {
		const fetchHistory = vi.fn(async (rangeSecs: number) => ({
			points: [BASE_POINT, SECOND_POINT],
			rangeSecs,
		}));

		renderPreview(fetchHistory);

		expect(await screen.findByText("CPU usage")).toBeVisible();
		expect(fetchHistory).toHaveBeenCalledWith(900, 120);

		const trigger = screen.getByRole("combobox", { name: "Time range" });
		fireEvent.click(trigger);

		const option24h = await screen.findByRole("option", { name: "24h" });
		fireEvent.click(option24h);

		await waitFor(() => {
			expect(fetchHistory).toHaveBeenCalledWith(86_400, 120);
		});
	});

	it("switches labels cleanly in pt-BR", async () => {
		renderPreview(
			vi.fn(async (rangeSecs: number) => ({
				points: [BASE_POINT, SECOND_POINT],
				rangeSecs,
			})),
		);

		expect(await screen.findByText("CPU usage")).toBeVisible();

		await act(async () => {
			await i18n.changeLanguage("pt-BR");
		});

		expect(await screen.findByText("Histórico de telemetria")).toBeVisible();
		expect(
			screen.getByText(
				"Visualize gráficos básicos do histórico salvo em SQLite.",
			),
		).toBeVisible();
		expect(
			screen.getByRole("combobox", { name: "Período" }),
		).toBeInTheDocument();
		expect(screen.getByText("Uso de CPU")).toBeVisible();
		expect(screen.getByText("Memória e SWAP")).toBeVisible();
	});
});
