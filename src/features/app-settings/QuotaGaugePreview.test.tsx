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

/** Rail buttons live in the "Providers" navigation, one per provider. */
function railButton(title: string): HTMLElement {
	const nav = screen.getByRole("navigation", { name: "Providers" });
	return within(nav).getByRole("button", {
		name: new RegExp(`^${title}\\b`),
	});
}

describe("QuotaGaugePreview", () => {
	it("renders the provider rail and one interactive preview for the selection", () => {
		render(<QuotaGaugePreview />);

		for (const title of ["Claude", "Codex", "Platon", "Meta", "OpenRouter"]) {
			expect(railButton(title)).toBeInTheDocument();
		}
		expect(railButton("Claude")).toHaveAttribute("aria-pressed", "true");

		const claude = screen.getByRole("region", { name: "Claude" });
		expect(within(claude).getAllByRole("img")).toHaveLength(1);
		expect(
			within(claude).getByRole("button", { name: "Weekly bottleneck" }),
		).toBeInTheDocument();
		expect(screen.queryByRole("region", { name: "Codex" })).toBeNull();
	});

	it("switches the detail when another provider is selected in the rail", () => {
		render(<QuotaGaugePreview />);

		fireEvent.click(railButton("Platon"));

		expect(railButton("Platon")).toHaveAttribute("aria-pressed", "true");
		expect(railButton("Claude")).toHaveAttribute("aria-pressed", "false");
		const platon = screen.getByRole("region", { name: "Platon" });
		expect(within(platon).getAllByRole("img")).toHaveLength(1);
		expect(within(platon).getByText(/Auto \(/)).toBeInTheDocument();
		expect(within(platon).getByText(/Named \(/)).toBeInTheDocument();
		expect(screen.queryByRole("region", { name: "Claude" })).toBeNull();

		fireEvent.click(railButton("OpenRouter"));
		const openRouter = screen.getByRole("region", { name: "OpenRouter" });
		expect(within(openRouter).getAllByRole("img")).toHaveLength(1);
		expect(within(openRouter).getAllByText(/Limit/).length).toBeGreaterThan(0);
	});

	it("starts at Normal and loads the weekly bottleneck preset", () => {
		render(<QuotaGaugePreview />);

		const claude = screen.getByRole("region", { name: "Claude" });
		expect(
			within(claude).getByRole("button", { name: "Normal" }),
		).toHaveAttribute("aria-pressed", "true");
		expect(within(claude).queryByText("!")).toBeNull();

		fireEvent.click(
			within(claude).getByRole("button", { name: "Weekly bottleneck" }),
		);
		expect(within(claude).getAllByText("!")).toHaveLength(1);
		expect(within(claude).getAllByRole("slider")[0]).toHaveAttribute(
			"aria-valuenow",
			"35",
		);
		expect(within(claude).getAllByRole("slider")[1]).toHaveAttribute(
			"aria-valuenow",
			"92",
		);
	});

	it("loads state presets into the interactive gauge", () => {
		render(<QuotaGaugePreview />);

		const claude = screen.getByRole("region", { name: "Claude" });
		fireEvent.click(within(claude).getByRole("button", { name: "Critical" }));
		expect(within(claude).getAllByRole("slider")[0]).toHaveAttribute(
			"aria-valuenow",
			"95",
		);
		expect(within(claude).getAllByRole("slider")[1]).toHaveAttribute(
			"aria-valuenow",
			"92",
		);
		expect(
			within(claude).getByRole("img", { name: /Claude: 5h 95%, 7d 92%/ }),
		).toBeInTheDocument();

		fireEvent.click(within(claude).getByRole("button", { name: "Empty" }));
		expect(within(claude).getAllByRole("slider")[0]).toHaveAttribute(
			"aria-valuenow",
			"0",
		);
		expect(within(claude).getAllByRole("slider")[1]).toHaveAttribute(
			"aria-valuenow",
			"0",
		);
	});

	it.each(["Claude", "Codex", "Meta"])(
		"recomputes %s bottleneck from both sliders without selecting a preset",
		(title) => {
			render(<QuotaGaugePreview />);
			fireEvent.click(railButton(title));
			const region = within(screen.getByRole("region", { name: title }));
			const primary = region.getByRole("slider", { name: "5h" });
			const weekly = region.getByRole("slider", { name: "7d" });

			fireEvent.keyDown(primary, { key: "PageDown" });
			fireEvent.keyDown(primary, { key: "PageDown" });
			fireEvent.keyDown(weekly, { key: "End" });
			fireEvent.keyDown(weekly, { key: "PageDown" });

			expect(primary).toHaveAttribute("aria-valuenow", "30");
			expect(weekly).toHaveAttribute("aria-valuenow", "90");
			expect(region.getByText("!")).toBeInTheDocument();
			expect(
				region.getByRole("button", { name: "Weekly bottleneck" }),
			).toHaveAttribute("aria-pressed", "false");

			fireEvent.keyDown(primary, { key: "End" });
			expect(region.queryByText("!")).toBeNull();
		},
	);

	it("suppresses the simulated bottleneck while disabled or offline", () => {
		render(<QuotaGaugePreview />);
		const region = within(screen.getByRole("region", { name: "Claude" }));
		fireEvent.click(region.getByRole("button", { name: "Weekly bottleneck" }));
		const toggle = region.getByRole("switch", {
			name: "Weekly bottleneck (5h + 7d)",
		});
		const offline = region.getByRole("switch", { name: "Offline" });

		fireEvent.click(toggle);
		expect(region.queryByText("!")).toBeNull();
		fireEvent.click(offline);
		fireEvent.click(toggle);
		expect(region.queryByText("!")).toBeNull();
		fireEvent.click(offline);
		expect(region.getByText("!")).toBeInTheDocument();
	});

	it("offers the bottleneck preset for Codex and Meta", () => {
		render(<QuotaGaugePreview />);

		for (const title of ["Codex", "Meta"] as const) {
			fireEvent.click(railButton(title));
			const region = screen.getByRole("region", { name: title });
			fireEvent.click(
				within(region).getByRole("button", { name: "Weekly bottleneck" }),
			);
			expect(within(region).getAllByRole("img")).toHaveLength(1);
			expect(within(region).getAllByText("!")).toHaveLength(1);
		}
	});

	it("hides the bottleneck toggle for unsupported providers but keeps the offline switch", () => {
		render(<QuotaGaugePreview />);

		for (const title of ["Platon", "OpenRouter"] as const) {
			fireEvent.click(railButton(title));
			const region = screen.getByRole("region", { name: title });
			expect(
				within(region).queryByRole("switch", {
					name: "Weekly bottleneck (5h + 7d)",
				}),
			).toBeNull();
			expect(
				within(region).getByRole("switch", { name: "Offline" }),
			).toBeInTheDocument();
		}
	});

	it("toggles the bottleneck preset per provider", () => {
		render(<QuotaGaugePreview />);

		const claude = screen.getByRole("region", { name: "Claude" });
		const toggle = within(claude).getByRole("switch", {
			name: "Weekly bottleneck (5h + 7d)",
		});
		expect(toggle).toBeChecked();

		fireEvent.click(toggle);
		expect(
			within(claude).queryByRole("button", { name: "Weekly bottleneck" }),
		).toBeNull();
		expect(toggle).not.toBeChecked();

		fireEvent.click(railButton("Codex"));
		const codex = screen.getByRole("region", { name: "Codex" });
		expect(
			within(codex).getByRole("button", { name: "Weekly bottleneck" }),
		).toBeInTheDocument();
		expect(
			within(codex).getByRole("switch", {
				name: "Weekly bottleneck (5h + 7d)",
			}),
		).toBeChecked();
	});

	it("drives the large gauge with the usage sliders and offline switch", () => {
		render(<QuotaGaugePreview />);

		const claude = screen.getByRole("region", { name: "Claude" });
		const big = within(claude).getByRole("img", {
			name: /Claude: 5h 50%, 7d 30%/,
		});
		expect(big).toBeInTheDocument();

		const slider5h = within(claude).getByRole("slider", { name: "5h" });
		expect(
			within(claude).getByRole("slider", { name: "7d" }),
		).toBeInTheDocument();
		expect(slider5h).toHaveAttribute("aria-valuenow", "50");
		expect(within(claude).getByText(/50% used/)).toBeInTheDocument();

		const offline = within(claude).getByRole("switch", { name: "Offline" });
		fireEvent.click(offline);
		expect(
			within(claude).getByRole("img", { name: /Claude: 5h —, 7d —/ }),
		).toBeInTheDocument();

		fireEvent.click(offline);
		expect(
			within(claude).getByRole("img", { name: /Claude: 5h 50%, 7d 30%/ }),
		).toBeInTheDocument();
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

	it("shows the dashed no-data track when Offline is enabled", () => {
		const { container } = render(<QuotaGaugePreview />);

		const claude = screen.getByRole("region", { name: "Claude" });
		fireEvent.click(within(claude).getByRole("switch", { name: "Offline" }));
		const offlineTracks = container.querySelectorAll(
			'[data-quota="5h-track"][stroke-dasharray="10 8"]',
		);
		expect(offlineTracks.length).toBeGreaterThanOrEqual(1);
	});

	it("applies the default palette to the preview without any change", () => {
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
