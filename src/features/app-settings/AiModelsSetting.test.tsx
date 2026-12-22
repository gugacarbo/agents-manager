import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AiModelsSetting } from "./AiModelsSetting";

const api = vi.hoisted(() => ({
	aiKeyConfigured: vi.fn(),
	saveAiKey: vi.fn(),
}));
vi.mock("@/bindings/tauri", () => ({ commands: api }));
vi.mock("@/lib/ipc/agents", () => ({ isTauriRuntime: () => true }));

afterEach(() => {
	cleanup();
	vi.resetAllMocks();
});

describe("Artificial Analysis key settings", () => {
	it("saves through IPC without putting the key in the mutation cache", async () => {
		api.aiKeyConfigured.mockResolvedValue(false);
		api.saveAiKey.mockResolvedValue(null);
		const client = new QueryClient({
			defaultOptions: { queries: { retry: false } },
		});
		render(
			<QueryClientProvider client={client}>
				<AiModelsSetting />
			</QueryClientProvider>,
		);
		await screen.findByText("Artificial Analysis key not configured");
		const field = screen.getByLabelText("API key");
		fireEvent.change(field, { target: { value: "test-key" } });
		fireEvent.click(screen.getByRole("button", { name: "Save key" }));
		await waitFor(() => expect(api.saveAiKey).toHaveBeenCalledWith("test-key"));
		await waitFor(() => expect(field).toHaveValue(""));
		expect(client.getMutationCache().getAll()).toHaveLength(0);
	});
});
