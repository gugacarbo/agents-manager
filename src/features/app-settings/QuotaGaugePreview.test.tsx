import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
	within,
} from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import {
	DEFAULT_GAUGE_COLORS,
	setProviderGaugeColors,
} from "@/lib/hooks/quota-gauge-colors";
import { QuotaGaugePreview } from "./QuotaGaugePreview";

afterEach(() => {
	cleanup();
	localStorage.clear();
});

/** "#f97316" → "rgb(249, 115, 22)" as serialized by the DOM. */
function hexToRgb(hex: string): string {
	const r = Number.parseInt(hex.slice(1, 3), 16);
	const g = Number.parseInt(hex.slice(3, 5), 16);
	const b = Number.parseInt(hex.slice(5, 7), 16);
	return `rgb(${r}, ${g}, ${b})`;
}

/** Rail buttons live in the "Providers" navigation, one per provider. */
function railButton(title: string): HTMLElement {
	const nav = screen.getByRole("navigation", { name: "Providers" });
	return within(nav).getByRole("button", {
		name: new RegExp(`^${title}\\b`),
	});
}

describe("QuotaGaugePreview", () => {
	it("renders the provider rail and shows only the selected provider's states", () => {
		render(<QuotaGaugePreview />);

		for (const title of ["Claude", "Codex", "Platon", "Meta", "OpenRouter"]) {
			expect(railButton(title)).toBeInTheDocument();
		}
		expect(railButton("Claude")).toHaveAttribute("aria-pressed", "true");

		// Claude (default selection) has 6 states in the detail.
		const claude = screen.getByRole("region", { name: "Claude" });
		expect(within(claude).getAllByRole("img")).toHaveLength(6);
		expect(within(claude).getByText("Weekly bottleneck")).toBeInTheDocument();

		// Other providers' details are not rendered until selected.
		expect(screen.queryByRole("region", { name: "Codex" })).toBeNull();
	});

	it("switches the detail when another provider is selected in the rail", () => {
		render(<QuotaGaugePreview />);

		fireEvent.click(railButton("Platon"));

		expect(railButton("Platon")).toHaveAttribute("aria-pressed", "true");
		expect(railButton("Claude")).toHaveAttribute("aria-pressed", "false");
		const platon = screen.getByRole("region", { name: "Platon" });
		expect(within(platon).getAllByRole("img")).toHaveLength(5);
		expect(within(platon).getByText(/Auto \(/)).toBeInTheDocument();
		expect(within(platon).getByText(/Named \(/)).toBeInTheDocument();
		expect(screen.queryByRole("region", { name: "Claude" })).toBeNull();

		fireEvent.click(railButton("OpenRouter"));
		const openRouter = screen.getByRole("region", { name: "OpenRouter" });
		expect(within(openRouter).getAllByRole("img")).toHaveLength(4);
		expect(within(openRouter).getAllByText(/Limit/).length).toBeGreaterThan(0);
	});

	it("shows the bottleneck exclamation only in the Claude bottleneck cell", () => {
		render(<QuotaGaugePreview />);

		const claude = screen.getByRole("region", { name: "Claude" });
		expect(within(claude).getAllByText("!")).toHaveLength(1);
	});

	it("shows the bottleneck variant for Codex and Meta (5h + 7d providers)", () => {
		render(<QuotaGaugePreview />);

		for (const title of ["Codex", "Meta"] as const) {
			fireEvent.click(railButton(title));
			const region = screen.getByRole("region", { name: title });
			expect(within(region).getByText("Weekly bottleneck")).toBeInTheDocument();
			expect(within(region).getAllByRole("img")).toHaveLength(6);
			expect(within(region).getAllByText("!")).toHaveLength(1);
		}
	});

	it("hides the bottleneck toggle and variant for single-window providers", () => {
		render(<QuotaGaugePreview />);

		for (const title of ["Platon", "OpenRouter"] as const) {
			fireEvent.click(railButton(title));
			const region = screen.getByRole("region", { name: title });
			expect(within(region).queryByRole("switch")).toBeNull();
		}
	});

	it("toggles the bottleneck variant per provider", () => {
		render(<QuotaGaugePreview />);

		const claude = screen.getByRole("region", { name: "Claude" });
		const toggle = within(claude).getByRole("switch", {
			name: "Weekly bottleneck (5h + 7d)",
		});
		expect(toggle).toBeChecked();

		fireEvent.click(toggle);
		expect(
			within(screen.getByRole("region", { name: "Claude" })).queryByText(
				"Weekly bottleneck",
			),
		).toBeNull();
		expect(toggle).not.toBeChecked();

		// The preference is per provider: Codex keeps its own toggle on.
		fireEvent.click(railButton("Codex"));
		const codex = screen.getByRole("region", { name: "Codex" });
		expect(within(codex).getByText("Weekly bottleneck")).toBeInTheDocument();
		expect(within(codex).getByRole("switch")).toBeChecked();
	});

	it("shows no header subtitle or threshold legend", () => {
		render(<QuotaGaugePreview />);

		expect(
			screen.getByRole("heading", { name: /Gauge preview/ }),
		).toBeInTheDocument();
		expect(
			screen.queryByText(/How the hexagonal indicator changes/),
		).toBeNull();
		expect(screen.queryByText("<75%")).toBeNull();
		expect(screen.queryByText("75–89%")).toBeNull();
		expect(screen.queryByText("90%+")).toBeNull();
	});

	it("shows a mini gauge preview in each provider rail tab", () => {
		render(<QuotaGaugePreview />);

		const nav = screen.getByRole("navigation", { name: "Providers" });
		expect(within(nav).getAllByRole("img")).toHaveLength(5);
	});

	it("colors each cell's percentages by tier", () => {
		const { container } = render(<QuotaGaugePreview />);

		for (const tone of ["normal", "warning", "critical"] as const) {
			const rgb = hexToRgb(DEFAULT_GAUGE_COLORS.claude[tone]);
			expect(
				container.querySelectorAll(`[style*="color: ${rgb}"]`).length,
			).toBeGreaterThan(0);
		}
	});

	it("includes an offline (dashed, no-data) variant in the selected detail", () => {
		const { container } = render(<QuotaGaugePreview />);

		const offlineTracks = container.querySelectorAll(
			'[data-quota="5h-track"][stroke-dasharray="10 8"]',
		);
		// Only the detail's offline cell contributes the dashed track.
		expect(offlineTracks.length).toBeGreaterThanOrEqual(1);
	});

	it("applies the default palette to the preview cells without any change", () => {
		const { container } = render(<QuotaGaugePreview />);

		const claude = screen.getByRole("region", { name: "Claude" });
		const outer = claude.querySelector('[data-quota="5h"]');
		expect(outer?.getAttribute("stroke")).toBe("#acdab5");
		expect(container.querySelector('[stroke="#acdab5"]')).not.toBeNull();
	});

	it("always shows a per-provider reset button in the detail, disabled at defaults", () => {
		render(<QuotaGaugePreview />);

		const resets = screen.getAllByRole("button", { name: /Reset colors/ });
		// Only the selected provider's reset lives in the detail.
		expect(resets).toHaveLength(1);
		expect(resets[0]).toBeDisabled();
	});

	it("enables reset after a color change and restores the defaults", () => {
		render(<QuotaGaugePreview />);

		const claude = screen.getByRole("region", { name: "Claude" });
		const reset = within(claude).getByRole("button", {
			name: "Claude — Reset colors",
		});
		expect(reset).toBeDisabled();

		act(() => setProviderGaugeColors("claude", { normal: "#112233" }));
		expect(reset).toBeEnabled();
		// The rail marks the customized provider.
		expect(railButton("Claude")).toHaveAccessibleName(/Claude — custom colors/);

		fireEvent.click(reset);
		expect(reset).toBeDisabled();
		expect(railButton("Claude")).toHaveAccessibleName(/^Claude$/);
	});

	it("applies a tone typed in the hex field", () => {
		render(<QuotaGaugePreview />);

		const claude = screen.getByRole("region", { name: "Claude" });
		const outer = claude.querySelector('[data-quota="5h"]');
		expect(outer?.getAttribute("stroke")).toBe("#acdab5");

		const hex = within(claude).getByLabelText("Claude Normal hex");
		fireEvent.change(hex, { target: { value: "#112233" } });

		expect(outer?.getAttribute("stroke")).toBe("#112233");
	});

	it("marks an invalid hex draft and links the error hint", () => {
		render(<QuotaGaugePreview />);

		const claude = screen.getByRole("region", { name: "Claude" });
		const hex = within(claude).getByLabelText("Claude Normal hex");
		expect(hex).toHaveAttribute("aria-invalid", "false");

		fireEvent.change(hex, { target: { value: "#zz" } });

		expect(hex).toHaveAttribute("aria-invalid", "true");
		expect(hex).toHaveAccessibleDescription(/Invalid hex/);
	});

	it("does not leak a hex draft across providers", () => {
		render(<QuotaGaugePreview />);

		const claude = screen.getByRole("region", { name: "Claude" });
		const hex = within(claude).getByLabelText("Claude Normal hex");
		fireEvent.change(hex, { target: { value: "#12" } });

		fireEvent.click(railButton("Codex"));
		const codex = screen.getByRole("region", { name: "Codex" });
		expect(within(codex).getByLabelText("Codex Normal hex")).toHaveValue(
			DEFAULT_GAUGE_COLORS.codex.normal,
		);

		fireEvent.click(railButton("Claude"));
		const back = screen.getByRole("region", { name: "Claude" });
		expect(within(back).getByLabelText("Claude Normal hex")).toHaveValue(
			DEFAULT_GAUGE_COLORS.claude.normal,
		);
	});
});
