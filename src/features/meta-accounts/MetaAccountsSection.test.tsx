import { cleanup, render, screen } from "@testing-library/react";
import type { ComponentProps } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { MetaAccountsSection } from "./MetaAccountsSection";

type AccountState = ComponentProps<typeof MetaAccountsSection>["accountState"];

function renderSection(credentialSource: "oAuth" | "environment") {
	const accountState = {
		accounts: [
			{
				id: "meta-1",
				name: "person",
				status: "ready",
				credentialSource,
				email: null,
				usage: null,
				stale: false,
				error: null,
				quotaIcon: null,
			},
		],
		busyIds: new Set<string>(),
	} as unknown as AccountState;
	return render(
		<MetaAccountsSection
			accountState={accountState}
			addDialogOpen={false}
			onAddDialogOpenChange={vi.fn()}
		/>,
	);
}

afterEach(cleanup);

describe("MetaAccountsSection", () => {
	it("warns that subscription quotas come from an undocumented endpoint", () => {
		renderSection("oAuth");
		expect(screen.getByText(/endpoint Meta does not document/)).toBeVisible();
	});

	it("does not warn when only API keys are registered", () => {
		renderSection("environment");
		expect(screen.queryByText(/endpoint Meta does not document/)).toBeNull();
	});
});
