import {
	cleanup,
	fireEvent,
	render,
	screen,
	within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AiModelsPage } from "./AiModelsPage";

vi.mock("@/lib/hooks/use-ai-key", () => ({
	useAiKeyStatus: () => ({ data: true, isLoading: false, isError: false }),
	openAiKeySettings: vi.fn(),
}));

const models = Array.from({ length: 5 }, (_, i) => ({
	id: `model-${i}`,
	name: `Model ${i}`,
	model_creator: { name: i % 2 ? "Provider B" : "Provider A" },
	evaluations: { artificial_analysis_intelligence_index: 40 + i },
	artificial_analysis_intelligence_index_cost: {
		cost_per_task: { total_cost: 5 - i },
	},
	performance_v3: { mean_output_tokens_per_second: 20 + i },
	pricing: { price_1m_input_tokens: i, price_1m_output_tokens: i + 1 },
}));

describe("AI model exploration", () => {
	beforeEach(() => {
		localStorage.setItem(
			"ai-models-aa-v1",
			JSON.stringify({
				models,
				updated: "2026-01-01T12:00:00Z",
			}),
		);
	});
	afterEach(() => {
		cleanup();
		localStorage.clear();
	});

	it("preserves selection and filters between chart and table", () => {
		render(<AiModelsPage />);
		fireEvent.change(screen.getByRole("combobox", { name: "Provider" }), {
			target: { value: "Provider A" },
		});
		expect(screen.getByRole("combobox", { name: "Provider" })).toHaveValue(
			"Provider A",
		);
		fireEvent.click(screen.getByRole("button", { name: "Select Model 0" }));
		fireEvent.click(screen.getByRole("button", { name: "Table" }));
		expect(screen.getByText("3 models")).toBeVisible();
		expect(
			screen.getAllByRole("button", { name: "Remove Model 0" })[0],
		).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: "Chart" }));
		expect(screen.getByRole("combobox", { name: "Provider" })).toHaveValue(
			"Provider A",
		);
		fireEvent.click(
			screen.getByRole("button", { name: "Mean speed (tokens/s)" }),
		);
		expect(
			screen.getByRole("button", { name: "Mean speed (tokens/s)" }),
		).toHaveAttribute("aria-pressed", "true");
	});

	it("plots catalog models until selection narrows the chart", () => {
		render(<AiModelsPage />);
		const chart = screen
			.getByRole("heading", { name: "Model landscape" })
			.closest("[aria-labelledby]");
		expect(chart).not.toBeNull();
		expect(
			within(chart as HTMLElement).getByRole("button", { name: "Model 0" }),
		).toBeVisible();
		fireEvent.click(screen.getByRole("button", { name: "Select Model 0" }));
		expect(
			within(chart as HTMLElement).getByRole("button", { name: "Model 0" }),
		).toHaveAttribute("aria-pressed", "true");
		expect(
			within(chart as HTMLElement).queryByRole("button", { name: "Model 1" }),
		).toBeNull();
		expect(screen.getByRole("heading", { name: "Model 0" })).toBeVisible();
	});

	it("allows unlimited comparison and highlights the best values", () => {
		render(<AiModelsPage />);
		for (let i = 0; i < 5; i++)
			fireEvent.click(
				screen.getByRole("button", { name: `Select Model ${i}` }),
			);
		const comparison = screen
			.getByRole("heading", { name: "Compare models" })
			.closest("[aria-labelledby]");
		expect(
			within(comparison as HTMLElement).getAllByRole("heading", { level: 3 }),
		).toHaveLength(5);
		expect(
			within(comparison as HTMLElement).getByRole("button", {
				name: "Remove Model 4",
			}),
		).toBeEnabled();
		expect(
			within(comparison as HTMLElement).getAllByText("Best value").length,
		).toBeGreaterThan(0);
		const remove = screen.getAllByRole("button", { name: "Remove Model 0" })[0];
		if (!remove) throw new Error("Missing remove action");
		fireEvent.click(remove);
		expect(
			within(comparison as HTMLElement).getByRole("button", {
				name: "Remove Model 4",
			}),
		).toBeEnabled();
	});

	it("filters search and supports keyboard chart selection", () => {
		render(<AiModelsPage />);
		fireEvent.change(screen.getByRole("textbox", { name: "Search models" }), {
			target: { value: "Model 2" },
		});
		expect(screen.getByRole("button", { name: "Model 2" })).toBeInTheDocument();
		expect(screen.queryByRole("button", { name: "Model 1" })).toBeNull();
		fireEvent.click(screen.getByRole("button", { name: "Select Model 2" }));
		const point = screen.getByRole("button", { name: "Model 2" });
		expect(point).toHaveAttribute("aria-pressed", "true");
		fireEvent.keyDown(point, { key: "Enter" });
		expect(screen.getByText("0 models selected")).toBeVisible();
	});
});
