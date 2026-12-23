import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { i18n } from "@/lib/i18n";
import { SystemMonitorOffNotice } from "./SystemMonitorOffNotice";

const { ipc } = vi.hoisted(() => ({
	ipc: {
		getSystemMonitorEnabled: vi.fn(async () => false),
		saveSystemMonitorEnabled: vi.fn(async (enabled: boolean) => enabled),
		migrateSystemMonitorEnabled: vi.fn(async (enabled: boolean) => enabled),
		listenSystemMonitorEnabledChanged: vi.fn(async () => () => {}),
	},
}));

vi.mock("@/lib/ipc/system-monitor", () => ipc);

describe("SystemMonitorOffNotice", () => {
	beforeEach(() => {
		localStorage.clear();
		vi.clearAllMocks();
	});

	it("explains that nothing is recorded and turns the monitor on from the button", async () => {
		render(<SystemMonitorOffNotice />);

		const button = await screen.findByRole("button", {
			name: i18n.t("systemMonitor.off.turnOn"),
		});
		expect(
			screen.getByText(i18n.t("systemMonitor.off.title")),
		).toBeInTheDocument();
		fireEvent.click(button);

		await waitFor(() =>
			expect(ipc.saveSystemMonitorEnabled).toHaveBeenCalledWith(true),
		);
	});
});
