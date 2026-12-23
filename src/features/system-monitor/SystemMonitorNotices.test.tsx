import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { i18n } from "@/lib/i18n";
import { SystemMonitorNotices } from "./SystemMonitorNotices";

vi.mock("@/lib/ipc/system-monitor", () => ({
	getSystemMonitorEnabled: vi.fn(async () => true),
	saveSystemMonitorEnabled: vi.fn(async (enabled: boolean) => enabled),
	migrateSystemMonitorEnabled: vi.fn(async (enabled: boolean) => enabled),
	listenSystemMonitorEnabledChanged: vi.fn(async () => () => {}),
}));

describe("SystemMonitorNotices", () => {
	afterEach(cleanup);

	it("says history is not saved when the database is only in memory", () => {
		render(<SystemMonitorNotices persistent={false} />);

		expect(
			screen.getByText(i18n.t("systemMonitor.unsaved.title")),
		).toBeInTheDocument();
	});

	it("shows no persistence notice when history is saved to disk", () => {
		render(<SystemMonitorNotices persistent />);

		expect(
			screen.queryByText(i18n.t("systemMonitor.unsaved.title")),
		).not.toBeInTheDocument();
	});
});
