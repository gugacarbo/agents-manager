import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { OpenRouterAccount } from "@/lib/ipc/openrouter-accounts-api";
import { OpenRouterAddDialog } from "./OpenRouterAddDialog";

const ipc = vi.hoisted(() => ({
	openRouterAccountsQueryKey: ["openrouter-accounts"] as const,
	addOpenRouterAccount: vi.fn(),
	connectOpenRouterAccount: vi.fn(),
	cancelOpenRouterConnection: vi.fn(),
}));

vi.mock("@/lib/ipc/openrouter-accounts-api", () => ({
	...ipc,
	// Only the fields consumed by the dialog besides the hoisted fns.
}));

vi.mock("sonner", () => ({ toast: { success: vi.fn(), error: vi.fn() } }));

const account: OpenRouterAccount = {
	id: "or-1",
	name: "My account",
	source: "api_key",
	usage: null,
	lastCheckedAt: null,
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

function expectSecretNotPersisted(secret: string) {
	for (const storage of [localStorage, sessionStorage]) {
		const entries = Array.from({ length: storage.length }, (_, i) => {
			const key = storage.key(i) ?? "";
			return `${key}=${storage.getItem(key) ?? ""}`;
		});
		expect(entries.join("\n")).not.toContain(secret);
	}
}

function deferred<T>() {
	let resolve!: (value: T) => void;
	let reject!: (reason?: unknown) => void;
	const promise = new Promise<T>((res, rej) => {
		resolve = res;
		reject = rej;
	});
	return { promise, resolve, reject };
}

function renderDialog(
	props: {
		onOpenChange?: (open: boolean) => void;
		onAdded?: (account: OpenRouterAccount) => void;
	} = {},
) {
	const queryClient = new QueryClient({
		defaultOptions: { queries: { retry: false } },
	});
	return render(
		<QueryClientProvider client={queryClient}>
			<OpenRouterAddDialog
				open
				onOpenChange={props.onOpenChange ?? vi.fn<(open: boolean) => void>()}
				onAdded={props.onAdded ?? vi.fn<(account: OpenRouterAccount) => void>()}
			/>
		</QueryClientProvider>,
	);
}

beforeEach(() => {
	vi.clearAllMocks();
	ipc.addOpenRouterAccount.mockResolvedValue(account);
	ipc.connectOpenRouterAccount.mockResolvedValue(account);
	ipc.cancelOpenRouterConnection.mockResolvedValue(undefined);
});

afterEach(() => {
	cleanup();
	localStorage.clear();
});

describe("OpenRouterAddDialog", () => {
	it("defaults to OAuth and reveals the manual API key form on demand", () => {
		renderDialog();
		expect(screen.getByLabelText("Name (optional)")).toBeVisible();
		expect(screen.queryByLabelText("API key")).not.toBeInTheDocument();
		expect(
			screen.getByRole("button", { name: "Connect with OpenRouter" }),
		).toBeVisible();

		fireEvent.click(screen.getByRole("button", { name: "Add API key" }));
		const key = screen.getByLabelText("API key");
		expect(key).toBeVisible();
		expect(key).toHaveAttribute("type", "password");
		expect(
			screen.queryByRole("button", { name: "Connect with OpenRouter" }),
		).not.toBeInTheDocument();
	});

	it("adds an account by API key with the trimmed name and key", async () => {
		const onAdded = vi.fn<(account: OpenRouterAccount) => void>();
		const onOpenChange = vi.fn<(open: boolean) => void>();
		renderDialog({ onAdded, onOpenChange });

		fireEvent.click(screen.getByRole("button", { name: "Add API key" }));
		fireEvent.change(screen.getByLabelText("Name (optional)"), {
			target: { value: "  My account  " },
		});
		const key = screen.getByLabelText("API key");
		fireEvent.change(key, { target: { value: "  sk-or-secret  " } });
		fireEvent.click(screen.getByRole("button", { name: "Add API key" }));

		await waitFor(() => expect(onAdded).toHaveBeenCalledWith(account));
		expect(ipc.addOpenRouterAccount).toHaveBeenCalledWith(
			"My account",
			"sk-or-secret",
		);
		expectSecretNotPersisted("sk-or-secret");
	});

	it("defaults the account name to OpenRouter when left blank", async () => {
		const onAdded = vi.fn<(account: OpenRouterAccount) => void>();
		renderDialog({ onAdded });

		fireEvent.click(screen.getByRole("button", { name: "Add API key" }));
		fireEvent.change(screen.getByLabelText("API key"), {
			target: { value: "sk-or-secret" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Add API key" }));

		await waitFor(() => expect(onAdded).toHaveBeenCalled());
		expect(ipc.addOpenRouterAccount).toHaveBeenCalledWith(
			"OpenRouter",
			"sk-or-secret",
		);
	});

	it("connects via OAuth and reports the added account", async () => {
		const onAdded = vi.fn<(account: OpenRouterAccount) => void>();
		renderDialog({ onAdded });

		fireEvent.change(screen.getByLabelText("Name (optional)"), {
			target: { value: "Work" },
		});
		fireEvent.click(
			screen.getByRole("button", { name: "Connect with OpenRouter" }),
		);

		await waitFor(() => expect(onAdded).toHaveBeenCalledWith(account));
		expect(ipc.connectOpenRouterAccount).toHaveBeenCalledWith("Work");
	});

	it("shows a pending OAuth status and cancels the authorization", async () => {
		const pending = deferred<OpenRouterAccount>();
		ipc.connectOpenRouterAccount.mockReturnValue(pending.promise);
		renderDialog();

		fireEvent.click(
			screen.getByRole("button", { name: "Connect with OpenRouter" }),
		);
		expect(
			await screen.findByText("Finish authorization in your browser."),
		).toBeVisible();

		fireEvent.click(
			screen.getByRole("button", { name: "Cancel authorization" }),
		);
		await waitFor(() =>
			expect(ipc.cancelOpenRouterConnection).toHaveBeenCalledTimes(1),
		);
		pending.reject(new Error("cancelled"));
	});

	it("surfaces mutation failures as an alert without closing or adding", async () => {
		ipc.addOpenRouterAccount.mockRejectedValue(new Error("Invalid API key."));
		const onAdded = vi.fn<(account: OpenRouterAccount) => void>();
		const onOpenChange = vi.fn<(open: boolean) => void>();
		renderDialog({ onAdded, onOpenChange });

		fireEvent.click(screen.getByRole("button", { name: "Add API key" }));
		fireEvent.change(screen.getByLabelText("API key"), {
			target: { value: "sk-bad" },
		});
		fireEvent.click(screen.getByRole("button", { name: "Add API key" }));

		expect(await screen.findByRole("alert")).toHaveTextContent(
			"Invalid API key.",
		);
		expect(onAdded).not.toHaveBeenCalled();
		expect(onOpenChange).not.toHaveBeenCalledWith(false);
		expectSecretNotPersisted("sk-bad");
	});
});
