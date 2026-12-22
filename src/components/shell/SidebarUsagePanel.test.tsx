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
import { SidebarUsagePanel } from "./SidebarUsagePanel";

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

function renderPanel({
	accounts,
	...monitor
}: React.ComponentProps<typeof SidebarUsagePanel>["monitor"] &
	Pick<React.ComponentProps<typeof SidebarUsagePanel>, "accounts"> = {}) {
	const client = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
	return render(
		<QueryClientProvider client={client}>
			<TooltipProvider>
				<SidebarUsagePanel
					accounts={accounts}
					monitor={{ enabled: true, ...monitor }}
				/>
			</TooltipProvider>
		</QueryClientProvider>,
	);
}

describe("SidebarUsagePanel", () => {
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

	afterEach(cleanup);

	it("hides individual metrics toggled via the quick popover (case 2)", async () => {
		const fetchMetrics = vi.fn().mockResolvedValue(FULL_SNAPSHOT);
		renderPanel({ fetchMetrics, initialData: FULL_SNAPSHOT });

		const region = screen.getByRole("region", { name: "System monitor" });
		fireEvent.click(
			screen.getByRole("button", { name: "Configure system monitor" }),
		);
		const swapSwitch = await screen.findByRole("switch", { name: "SWAP" });
		fireEvent.click(swapSwitch);

		await waitFor(() => {
			expect(within(region).queryByText("SWAP")).not.toBeInTheDocument();
		});
		expect(within(region).getByText("CPU")).toBeInTheDocument();
	});

	it("collapses accounts and metrics together and persists the choice", async () => {
		const accounts = (compact: boolean) => (
			<section>{compact ? "gauges" : "rows"}</section>
		);
		renderPanel({ initialData: FULL_SNAPSHOT, accounts });
		expect(screen.getByText("rows")).toBeInTheDocument();

		fireEvent.click(screen.getByRole("button", { name: "Collapse usage" }));

		expect(await screen.findByText("gauges")).toBeInTheDocument();
		expect(screen.queryByText("CPU")).not.toBeInTheDocument();
		cleanup();
		renderPanel({ initialData: FULL_SNAPSHOT, accounts });
		expect(screen.getByText("gauges")).toBeInTheDocument();
	});

	it("collapses to side-by-side icon-and-bar/value items and expands again", async () => {
		const onOpenHistory = vi.fn();
		const fetchMetrics = vi.fn().mockResolvedValue(FULL_SNAPSHOT);
		renderPanel({ fetchMetrics, initialData: FULL_SNAPSHOT, onOpenHistory });

		const collapseButton = screen.getByRole("button", {
			name: "Collapse usage",
		});
		expect(collapseButton).toHaveAttribute("aria-expanded", "true");
		expect(screen.getByText("24.5 W")).toBeInTheDocument();

		fireEvent.click(collapseButton);

		await waitFor(() => {
			expect(
				screen.getByRole("button", { name: "Expand usage" }),
			).toHaveAttribute("aria-expanded", "false");
		});
		// The title and its toggle stay visible; only the configure button goes.
		expect(screen.getByText("Usage")).toBeInTheDocument();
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

		fireEvent.click(screen.getByRole("button", { name: "Expand usage" }));

		await waitFor(() => {
			expect(screen.getByText("24.5 W")).toBeInTheDocument();
		});
		expect(screen.getByText("CPU")).toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Configure system monitor" }),
		).toBeInTheDocument();
	});

	it("starts collapsed when the preference was persisted collapsed", () => {
		setSystemMonitorCollapsed(true);
		renderPanel({ initialData: FULL_SNAPSHOT });

		expect(
			screen.getByRole("button", { name: "Expand usage" }),
		).toHaveAttribute("aria-expanded", "false");
		// Power has no percent bar, so its current value stays visible.
		expect(screen.getByText("24.5 W")).toBeInTheDocument();
		expect(screen.queryByText("CPU")).not.toBeInTheDocument();
		expect(
			screen.queryByRole("button", { name: "Configure system monitor" }),
		).not.toBeInTheDocument();
	});
});
