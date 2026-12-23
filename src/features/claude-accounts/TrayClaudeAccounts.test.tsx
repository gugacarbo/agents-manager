import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { setQuotaDisplay } from "@/lib/hooks/quota-display";
import type { SwitcherAccount_Serialize } from "@/lib/ipc/claude-accounts";
import { TrayClaudeAccounts } from "./TrayClaudeAccounts";

const account = {
	uuid: "a1",
	orgUuid: "o1",
	displayName: "Personal",
	email: "p@example.com",
	plan: "pro",
	active: true,
	usage: null,
	problem: null,
} as unknown as SwitcherAccount_Serialize;

afterEach(() => {
	cleanup();
	localStorage.clear();
});

describe("TrayClaudeAccounts", () => {
	it("says what the percentages count, following the display setting", () => {
		render(
			<TrayClaudeAccounts
				accounts={[account]}
				nowMs={0}
				isBusy={false}
				isPointerInside={false}
				hoveredAccountId={null}
				confirmingSwitchId={null}
				isSwitchingAccount={() => false}
				onSwitch={() => {}}
				onConfirmSwitch={() => {}}
				onCancelSwitch={() => {}}
			/>,
		);
		expect(screen.getByText("Showing quota used")).toBeInTheDocument();

		act(() => setQuotaDisplay("remaining"));

		expect(screen.getByText("Showing quota remaining")).toBeInTheDocument();
	});
});
