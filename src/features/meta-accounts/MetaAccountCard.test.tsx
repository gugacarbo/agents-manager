import {
	cleanup,
	fireEvent,
	render,
	screen,
	within,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { i18n } from "@/lib/i18n";
import type { MetaAccount } from "@/lib/ipc/meta-accounts";
import { MetaAccountCard } from "./MetaAccountCard";

const oauthAccount: MetaAccount = {
	id: "meta-1",
	name: "person@example.com",
	status: "ready",
	credentialSource: "oAuth",
	email: "person@example.com",
	usage: {
		fetchedAt: "2026-12-10T12:00:00.000Z",
		email: "person@example.com",
		plan: "Power Usage",
		subscriptionActive: true,
		billingKind: "subscriptionWindow",
		fiveHour: {
			usedPercent: 12,
			windowDurationMins: 300,
			resetAt: "2026-12-10T15:00:00.000Z",
		},
		weekly: {
			usedPercent: 34.5,
			windowDurationMins: 10080,
			resetAt: "2026-12-17T12:00:00.000Z",
		},
	},
	stale: false,
	error: null,
	quotaIcon: {
		outerPct: 0,
		outerTone: "offline",
		outerTrackTone: "offline",
		innerPct: null,
		innerTone: "offline",
		innerTrackTone: "offline",
		showExclamation: false,
		offline: true,
	},
};

const paygAccount: MetaAccount = {
	...oauthAccount,
	id: "meta-2",
	name: "META_API_KEY",
	status: "ready",
	credentialSource: "environment",
	email: null,
	usage: {
		fetchedAt: "2026-12-10T12:00:00.000Z",
		email: null,
		plan: null,
		subscriptionActive: false,
		billingKind: "payAsYouGo",
		fiveHour: null,
		weekly: null,
	},
};

afterEach(() => {
	cleanup();
	localStorage.clear();
	void i18n.changeLanguage("en");
});

describe("MetaAccountCard", () => {
	it("renders subscription windows with plan and percent", () => {
		render(
			<MetaAccountCard
				account={oauthAccount}
				isBusy={false}
				onRefresh={vi.fn()}
				onRemove={vi.fn()}
			/>,
		);
		expect(screen.getByText("Power Usage")).toBeVisible();
		expect(screen.getByText("5h")).toBeVisible();
		expect(screen.getByText("12%")).toBeVisible();
		expect(screen.getByText("Weekly")).toBeVisible();
		expect(screen.getByText("35%")).toBeVisible();
	});

	it("renders the pay-as-you-go note without invented quota bars", () => {
		render(
			<MetaAccountCard
				account={paygAccount}
				isBusy={false}
				onRefresh={vi.fn()}
				onRemove={vi.fn()}
			/>,
		);
		expect(screen.getByText("Pay as you go")).toBeVisible();
		expect(screen.getByText("API key")).toBeVisible();
		expect(
			screen.getByText(/does not publish usage for API keys/),
		).toBeVisible();
	});

	it("tones the plan dot from the status enum in pt-BR, not the translated label", async () => {
		await i18n.changeLanguage("pt-BR");
		const { rerender } = render(
			<MetaAccountCard
				account={oauthAccount}
				isBusy={false}
				onRefresh={vi.fn()}
				onRemove={vi.fn()}
			/>,
		);

		const readyBadge = screen.getByRole("img", { name: /Pronta/ });
		const readyDot = readyBadge.querySelector("span[aria-hidden='true']");
		expect(readyDot).toHaveClass("bg-primary");
		expect(readyDot).not.toHaveClass("bg-destructive");

		rerender(
			<MetaAccountCard
				account={{ ...oauthAccount, status: "unavailable" }}
				isBusy={false}
				onRefresh={vi.fn()}
				onRemove={vi.fn()}
			/>,
		);

		const problemBadge = screen.getByRole("img", { name: /Indisponível/ });
		const problemDot = problemBadge.querySelector("span[aria-hidden='true']");
		expect(problemDot).toHaveClass("bg-destructive");
		expect(problemDot).not.toHaveClass("bg-primary");
	});

	it("renders the unavailable text when no window was checked", () => {
		render(
			<MetaAccountCard
				account={{ ...oauthAccount, usage: null, stale: true }}
				isBusy={false}
				onRefresh={vi.fn()}
				onRemove={vi.fn()}
			/>,
		);
		expect(screen.getByText("Usage has not been checked yet.")).toBeVisible();
	});

	it("asks before removing a Meta account in pt-BR", async () => {
		await i18n.changeLanguage("pt-BR");
		try {
			const onRemove = vi.fn();
			render(
				<MetaAccountCard
					account={oauthAccount}
					isBusy={false}
					onRefresh={vi.fn()}
					onRemove={onRemove}
				/>,
			);
			fireEvent.click(screen.getByRole("button", { name: /^Remover / }));
			const dialog = screen.getByRole("alertdialog");
			expect(dialog).toHaveTextContent("Remover conta da Meta?");
			expect(dialog).toHaveTextContent("Isso não revoga a credencial na Meta.");
			expect(
				within(dialog).getByRole("button", { name: "Cancelar" }),
			).toBeVisible();
			fireEvent.click(
				within(dialog).getByRole("button", { name: "Remover conta" }),
			);
			expect(onRemove).toHaveBeenCalledWith(oauthAccount.id);
		} finally {
			await i18n.changeLanguage("en");
		}
	});
});
