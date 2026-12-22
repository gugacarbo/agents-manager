import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AiModelsPage } from "./AiModelsPage";

const mocks = vi.hoisted(() => ({
	status: {
		data: undefined as boolean | undefined,
		isLoading: false,
		isError: false,
		isFetching: false,
		refetch: vi.fn(),
	},
	openSettings: vi.fn(),
}));

vi.mock("@/lib/hooks/use-ai-key", () => ({
	useAiKeyStatus: () => mocks.status,
	openAiKeySettings: mocks.openSettings,
}));

describe("AI model key status", () => {
	beforeEach(() => {
		localStorage.clear();
		mocks.status.data = undefined;
		mocks.status.isLoading = false;
		mocks.status.isError = false;
		mocks.status.isFetching = false;
		vi.clearAllMocks();
	});
	afterEach(cleanup);

	it("offers settings when the key is missing", () => {
		mocks.status.data = false;
		render(<AiModelsPage />);
		fireEvent.click(screen.getByRole("button", { name: "Open settings" }));
		expect(mocks.openSettings).toHaveBeenCalledOnce();
		expect(screen.getByRole("button", { name: "Refresh data" })).toBeDisabled();
	});

	it("offers retry when the keyring cannot be checked", () => {
		mocks.status.isError = true;
		render(<AiModelsPage />);
		expect(screen.getByText("Could not check API key")).toBeVisible();
		expect(screen.queryByRole("button", { name: "Open settings" })).toBeNull();
		fireEvent.click(screen.getByRole("button", { name: "Try again" }));
		expect(mocks.status.refetch).toHaveBeenCalledOnce();
	});

	it("asks for a refresh when configured without a catalog", () => {
		mocks.status.data = true;
		render(<AiModelsPage />);
		expect(
			screen.getByText("Refresh data to load the model catalog."),
		).toBeVisible();
		expect(screen.getByRole("button", { name: "Refresh data" })).toBeEnabled();
	});
});
