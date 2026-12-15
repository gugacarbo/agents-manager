import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
	within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import {
	SYSTEM_MONITOR_METRICS,
	setSystemMonitorCollapsed,
	setSystemMonitorEnabled,
	setSystemMonitorInterval,
	setSystemMonitorMetric,
} from "@/lib/hooks/system-monitor-preferences";
import { i18n } from "@/lib/i18n";
import type { SystemMetricsSnapshot } from "@/lib/ipc/system-monitor-schema";
import { SidebarSystemMonitor } from "./SidebarSystemMonitor";

const FULL_SNAPSHOT: SystemMetricsSnapshot = {
	cpu: {
		usagePercent: 42.3,
		coreCount: 16,
		loadAvg1m: 1.45,
		loadAvg5m: 1.2,
		loadAvg15m: 0.95,
	},
	ram: {
		usedBytes: 12 * 1024 ** 3,
		totalBytes: 32 * 1024 ** 3,
		usagePercent: 37.5,
	},
	swap: {
		usedBytes: 512 * 1024 ** 2,
		totalBytes: 8 * 1024 ** 3,
		usagePercent: 6.25,
	},
	gpu: {
		name: "amdgpu",
		usagePercent: 28,
		vramUsedBytes: 2.5 * 1024 ** 3,
		vramTotalBytes: 12 * 1024 ** 3,
		temperatureCelsius: 54,
	},
	network: {
		rxBytesPerSec: 2.4 * 1024 * 1024,
		txBytesPerSec: 320 * 1024,
	},
	storage: {
		usedBytes: 210 * 1024 ** 3,
		totalBytes: 500 * 1024 ** 3,
		usagePercent: 42,
		readBytesPerSec: 12 * 1024 * 1024,
		writeBytesPerSec: 4 * 1024 * 1024,
	},
	power: {
		totalWatts: 24.5,
		sources: [{ label: "amdgpu", watts: 24.5 }],
	},
};

function renderMonitor(
	props: Partial<React.ComponentProps<typeof SidebarSystemMonitor>> = {},
) {
	const client = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
	return render(
		<QueryClientProvider client={client}>
			<TooltipProvider>
				<SidebarSystemMonitor enabled {...props} />
			</TooltipProvider>
		</QueryClientProvider>,
	);
}

describe("SidebarSystemMonitor", () => {
	beforeEach(async () => {
		localStorage.clear();
		setSystemMonitorCollapsed(false);
		setSystemMonitorEnabled(true);
		setSystemMonitorInterval(2000);
		for (const metric of SYSTEM_MONITOR_METRICS) {
			setSystemMonitorMetric(metric, true);
		}
		await i18n.changeLanguage("en");
	});

	afterEach(async () => {
		cleanup();
		await i18n.changeLanguage("en");
	});

	it("renders all 7 metrics by default in desktop mode (case 1)", async () => {
		const fetchMetrics = vi.fn().mockResolvedValue(FULL_SNAPSHOT);
		renderMonitor({ fetchMetrics });

		expect(
			await screen.findByRole("region", { name: "System monitor" }),
		).toBeInTheDocument();
		expect(await screen.findByText("42%")).toBeInTheDocument();
		expect(screen.getByText("CPU")).toBeInTheDocument();
		expect(screen.getByText("RAM")).toBeInTheDocument();
		expect(screen.getByText("SWAP")).toBeInTheDocument();
		expect(screen.getByText("GPU")).toBeInTheDocument();
		expect(screen.getByText("NET")).toBeInTheDocument();
		expect(screen.getByText("DISK")).toBeInTheDocument();
		expect(screen.getByText("PWR")).toBeInTheDocument();
		expect(screen.getByText("24.5 W")).toBeInTheDocument();
		expect(fetchMetrics).toHaveBeenCalledTimes(1);
	});

	it("hides individual metrics toggled via the quick popover (case 2)", async () => {
		const fetchMetrics = vi.fn().mockResolvedValue(FULL_SNAPSHOT);
		renderMonitor({ fetchMetrics, initialData: FULL_SNAPSHOT });

		const region = screen.getByRole("region", { name: "System monitor" });
		fireEvent.click(
			within(region).getByRole("button", { name: "Configure system monitor" }),
		);
		const swapSwitch = await screen.findByRole("switch", { name: "SWAP" });
		fireEvent.click(swapSwitch);

		await waitFor(() => {
			expect(within(region).queryByText("SWAP")).not.toBeInTheDocument();
		});
		expect(within(region).getByText("CPU")).toBeInTheDocument();
	});

	it("hides the widget and stops polling when disabled or all metrics are off (case 3)", () => {
		const fetchMetrics = vi.fn().mockResolvedValue(FULL_SNAPSHOT);
		setSystemMonitorEnabled(false);
		const { container } = renderMonitor({ fetchMetrics });
		expect(container).toBeEmptyDOMElement();
		expect(fetchMetrics).not.toHaveBeenCalled();

		setSystemMonitorEnabled(true);
		for (const metric of SYSTEM_MONITOR_METRICS) {
			setSystemMonitorMetric(metric, false);
		}
		const second = renderMonitor({ fetchMetrics });
		expect(second.container).toBeEmptyDOMElement();
		expect(fetchMetrics).not.toHaveBeenCalled();
	});

	it("displays unavailable dashes without inventing zeros when sensors are absent (cases 5, 6, 7)", () => {
		const partial: SystemMetricsSnapshot = {
			...FULL_SNAPSHOT,
			swap: null,
			gpu: null,
			power: null,
		};
		renderMonitor({ initialData: partial });

		expect(screen.getAllByText("—").length).toBeGreaterThanOrEqual(3);
		expect(screen.getByText("CPU")).toBeInTheDocument();
	});

	it("shows a discrete error status when telemetry polling fails (case 10)", async () => {
		const fetchMetrics = vi.fn().mockRejectedValue(new Error("boom"));
		renderMonitor({ fetchMetrics });

		expect(
			await screen.findByText("Telemetry unavailable"),
		).toBeInTheDocument();
	});

	it("does not render or poll outside desktop runtime (case 11)", () => {
		const fetchMetrics = vi.fn().mockResolvedValue(FULL_SNAPSHOT);
		const { container } = renderMonitor({ enabled: false, fetchMetrics });
		expect(container).toBeEmptyDOMElement();
		expect(fetchMetrics).not.toHaveBeenCalled();
	});

	it("renders collapsed indicator button and updates labels/numbers for pt-BR (cases 9, 12)", async () => {
		await i18n.changeLanguage("pt-BR");
		renderMonitor({ initialData: FULL_SNAPSHOT });

		expect(
			screen.getByRole("region", { name: "Monitor do sistema" }),
		).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Monitor do sistema" }),
		).toBeInTheDocument();
		expect(screen.getByText("REDE")).toBeInTheDocument();
		expect(screen.getByText("DISCO")).toBeInTheDocument();
		expect(screen.getByText("ENERGIA")).toBeInTheDocument();
		expect(screen.getByText("24,5 W")).toBeInTheDocument();
	});

	it("invokes onOpenHistory when clicking a metric row or the collapsed indicator (SPEC-0022 case 2)", () => {
		const onOpenHistory = vi.fn();
		renderMonitor({ initialData: FULL_SNAPSHOT, onOpenHistory });

		fireEvent.click(screen.getByRole("button", { name: /^CPU:/ }));
		fireEvent.click(screen.getByRole("button", { name: "System monitor" }));

		expect(onOpenHistory).toHaveBeenCalledTimes(2);
	});

	it("collapses to side-by-side icon-and-bar/value items when clicking the top trigger line and expands again", async () => {
		const onOpenHistory = vi.fn();
		const fetchMetrics = vi.fn().mockResolvedValue(FULL_SNAPSHOT);
		renderMonitor({ fetchMetrics, initialData: FULL_SNAPSHOT, onOpenHistory });

		const collapseButton = screen.getByRole("button", {
			name: "Collapse system monitor",
		});
		expect(collapseButton).toHaveAttribute("aria-expanded", "true");
		expect(screen.getByText("24.5 W")).toBeInTheDocument();

		fireEvent.click(collapseButton);

		await waitFor(() => {
			expect(
				screen.getByRole("button", { name: "Expand system monitor" }),
			).toHaveAttribute("aria-expanded", "false");
		});
		// Compact side-by-side mode: no title or configure button — the top
		// line itself is the expand trigger (aria-expanded=false above).
		expect(screen.queryByText("System monitor")).not.toBeInTheDocument();
		expect(
			screen.queryByRole("button", { name: "Configure system monitor" }),
		).not.toBeInTheDocument();
		// Percent metrics show only icon + mini bar (no label/value),
		// metrics without a bar show their current value.
		expect(screen.queryByText("CPU")).not.toBeInTheDocument();
		expect(screen.queryByText("42.3%")).not.toBeInTheDocument();
		expect(screen.getByText("24.5 W")).toBeInTheDocument();
		expect(screen.getByRole("button", { name: /Power:/ })).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "CPU: 42.3%" }),
		).toBeInTheDocument();
		expect(onOpenHistory).not.toHaveBeenCalled();

		fireEvent.click(
			screen.getByRole("button", { name: "Expand system monitor" }),
		);

		await waitFor(() => {
			expect(screen.getByText("24.5 W")).toBeInTheDocument();
		});
		expect(screen.getByText("CPU")).toBeInTheDocument();
		expect(screen.getByText("System monitor")).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Configure system monitor" }),
		).toBeInTheDocument();
	});

	it("starts collapsed when the preference was persisted collapsed", () => {
		setSystemMonitorCollapsed(true);
		renderMonitor({ initialData: FULL_SNAPSHOT });

		expect(
			screen.getByRole("button", { name: "Expand system monitor" }),
		).toHaveAttribute("aria-expanded", "false");
		// Power has no percent bar, so its current value stays visible.
		expect(screen.getByText("24.5 W")).toBeInTheDocument();
		expect(screen.queryByText("CPU")).not.toBeInTheDocument();
		expect(screen.queryByText("System monitor")).not.toBeInTheDocument();
		expect(
			screen.queryByRole("button", { name: "Configure system monitor" }),
		).not.toBeInTheDocument();
	});
});
