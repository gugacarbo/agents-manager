import {
	cleanup,
	fireEvent,
	render,
	screen,
	within,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setQuotaDisplay } from "@/lib/hooks/quota-display";
import { i18n } from "@/lib/i18n";
import type { PlatonAccount } from "@/lib/ipc/platon-accounts";
import { PlatonAccountCard } from "./PlatonAccountCard";

// Mirror the component's host-locale money formatting so expectations hold anywhere.
const usd = new Intl.NumberFormat("en", {
	style: "currency",
	currency: "USD",
});
const moneyText = (value: number) =>
	usd.format(value).replace(/[\s\u00a0]+/g, " ");

const account: PlatonAccount = {
	id: "platon-1",
	name: "team-key-7f2a",
	credentialSource: "environment",
	keyAlias: "team-key-7f2a",
	status: "ready",
	usage: {
		fetchedAt: "2026-12-04T09:00:00Z",
		keyAlias: "team-key-7f2a",
		blocked: false,
		totalSpend: 120,
		creditsPerUsd: 20,
		currency: "USD",
		regime: "pools",
		windows: [
			{
				duration: "7d",
				maxBudget: 200,
				spent: 80,
				pct: 40,
				resetAt: "2026-12-05T00:00:00Z",
			},
		],
		pools: {
			modo: "pools",
			auto: [
				{
					duration: "7d",
					maxBudget: 100,
					spent: 40,
					pct: 40,
					resetAt: "2026-12-05T00:00:00Z",
					esgotado: false,
				},
			],
			nomeados: [
				{
					duration: "5h",
					maxBudget: 50,
					spent: 10,
					pct: 20,
					resetAt: "2026-12-04T14:00:00Z",
					esgotado: false,
				},
			],
		},
		payg: null,
	},
	rateLimits: {
		sampledAt: "2026-12-04T09:05:00Z",
		modelsAvailable: true,
		publicFreeModelsAvailable: true,
		inferenceAttempted: true,
		inferenceSucceeded: true,
		limits: {
			requestsLimit: 60,
			requestsRemaining: 53,
			tokensLimit: null,
			tokensRemaining: null,
			maxParallelRequestsLimit: 4,
			maxParallelRequestsRemaining: null,
		},
	},
	quotaIcon: {
		outerPct: 40,
		outerTone: "normal",
		outerTrackTone: "neutral",
		innerPct: 22.22222222222222,
		innerTone: "normal",
		innerTrackTone: "neutral",
		showExclamation: false,
		offline: false,
	},
	stale: true,
	error: "The last refresh failed.",
};

afterEach(() => {
	cleanup();
	localStorage.clear();
});

describe("PlatonAccountCard", () => {
	it("retains the latest usage and marks it out of date after a failed refresh", () => {
		render(
			<PlatonAccountCard
				account={account}
				isBusy={false}
				isRateTestBusy={false}
				rateTestError={null}
				onRefresh={vi.fn()}
				onRemove={vi.fn()}
				onTestRateLimits={vi.fn()}
			/>,
		);
		const card = screen.getByRole("article", { name: "team-key-7f2a" });
		expect(within(card).getByText("Out of date")).toBeVisible();
		expect(within(card).getByText("The last refresh failed.")).toBeVisible();
		expect(within(card).getByText(/800 credits/)).toBeVisible();
	});

	it("shows automatic and named budgets separately and uses spent by default", () => {
		render(
			<PlatonAccountCard
				account={account}
				isBusy={false}
				isRateTestBusy={false}
				rateTestError={null}
				onRefresh={vi.fn()}
				onRemove={vi.fn()}
				onTestRateLimits={vi.fn()}
			/>,
		);
		expect(
			screen.getByRole("heading", { name: "Automatic models" }),
		).toBeVisible();
		expect(screen.getByRole("heading", { name: "Named models" })).toBeVisible();
		expect(screen.getByText("40%")).toBeVisible();
		expect(screen.getByText("20%")).toBeVisible();
		// Meaning stays available to assistive tech and as a tooltip, like Claude/Codex.
		expect(screen.getAllByText(/used/)).toHaveLength(2);
		expect(
			screen.getByRole("group", { name: "Automatic models, 7d" }),
		).toHaveTextContent("40%");
	});

	it("uses remaining percentages when the app preference asks for them", () => {
		setQuotaDisplay("remaining");
		render(
			<PlatonAccountCard
				account={account}
				isBusy={false}
				isRateTestBusy={false}
				rateTestError={null}
				onRefresh={vi.fn()}
				onRemove={vi.fn()}
				onTestRateLimits={vi.fn()}
			/>,
		);
		expect(screen.getByText("60%")).toBeVisible();
		expect(screen.getByText("80%")).toBeVisible();
		expect(screen.getAllByText(/remaining/).length).toBeGreaterThanOrEqual(2);
	});

	it("shows pay-as-you-go spend and USD balance without a reset", () => {
		const usage = account.usage;
		if (!usage) throw new Error("Expected account usage for fixture.");
		render(
			<PlatonAccountCard
				account={{
					...account,
					usage: {
						...usage,
						totalSpend: 0.3,
						regime: "payg",
						windows: [
							{
								duration: "saldo",
								maxBudget: 2,
								spent: 0.3,
								pct: null,
								resetAt: null,
							},
						],
						pools: null,
						payg: {
							maxBudget: 2,
							spent: 0.3,
							restante: 1.7,
							esgotado: false,
						},
					},
				}}
				isBusy={false}
				isRateTestBusy={false}
				rateTestError={null}
				onRefresh={vi.fn()}
				onRemove={vi.fn()}
				onTestRateLimits={vi.fn()}
			/>,
		);
		expect(screen.getByText("Total spend").parentElement).toHaveTextContent(
			moneyText(0.3),
		);
		expect(
			screen.getByText(
				`Pay as you go budget: ${moneyText(0.3)} / ${moneyText(2)}`,
			),
		).toBeVisible();
		expect(
			screen.getByText(`Pay as you go balance: ${moneyText(1.7)}`),
		).toBeVisible();
		expect(screen.queryByText(/Resets/)).not.toBeInTheDocument();
	});

	it("asks before removing a Platon account in pt-BR", async () => {
		await i18n.changeLanguage("pt-BR");
		try {
			const onRemove = vi.fn();
			render(
				<PlatonAccountCard
					account={account}
					isBusy={false}
					isRateTestBusy={false}
					rateTestError={null}
					onRefresh={vi.fn()}
					onRemove={onRemove}
					onTestRateLimits={vi.fn()}
				/>,
			);
			fireEvent.click(
				screen.getByRole("button", { name: "Remover team-key-7f2a" }),
			);
			const dialog = screen.getByRole("alertdialog");
			expect(dialog).toHaveTextContent(
				"Remover team-key-7f2a deste app? Isso não revoga a chave na Platon.",
			);
			expect(
				within(dialog).getByRole("button", { name: "Remover conta" }),
			).toBeVisible();
			expect(onRemove).not.toHaveBeenCalled();
		} finally {
			await i18n.changeLanguage("en");
		}
	});

	it("confirms the explicit rate test and labels missing sample values unavailable", () => {
		const onTestRateLimits = vi.fn();
		render(
			<PlatonAccountCard
				account={account}
				isBusy={false}
				isRateTestBusy={false}
				rateTestError={null}
				onRefresh={vi.fn()}
				onRemove={vi.fn()}
				onTestRateLimits={onTestRateLimits}
			/>,
		);
		const limits = screen.getByRole("region", { name: "Rate limits" });
		fireEvent.click(
			within(limits).getByRole("button", {
				name: "Test rate limits for team-key-7f2a",
			}),
		);
		const dialog = screen.getByRole("alertdialog", {
			name: "Test rate limits",
		});
		expect(dialog).toHaveTextContent(
			"The app checks that auto-free is available at no cost, then sends one minimal inference to read the rate limits.",
		);
		expect(onTestRateLimits).not.toHaveBeenCalled();
		fireEvent.click(
			within(dialog).getByRole("button", { name: "Test rate limits" }),
		);
		expect(onTestRateLimits).toHaveBeenCalledWith("platon-1");
		expect(limits).toHaveTextContent("RPM");
		expect(limits).toHaveTextContent("53 remaining");
		expect(limits).toHaveTextContent("TPM");
		expect(limits).toHaveTextContent("Unavailable");
		expect(limits).toHaveTextContent("Sampled:");
	});
});
