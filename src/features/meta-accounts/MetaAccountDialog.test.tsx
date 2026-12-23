import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { i18n } from "@/lib/i18n";
import { MetaAccountDialog } from "./MetaAccountDialog";

function renderDialog(
	overrides: {
		activeAttempt?: {
			attemptId: string;
			userCode: string;
			verificationUrl: string;
		} | null;
	} = {},
) {
	return render(
		<MetaAccountDialog
			open
			onOpenChange={vi.fn()}
			onSubmit={vi.fn().mockResolvedValue(true)}
			isPending={false}
			errorMessage={null}
			activeAttempt={overrides.activeAttempt ?? null}
			isLoginPending={false}
			onBeginLogin={vi.fn().mockResolvedValue(null)}
			onPollLogin={vi.fn().mockResolvedValue(undefined)}
			onCancelLogin={vi.fn().mockResolvedValue(undefined)}
		/>,
	);
}

afterEach(() => {
	cleanup();
	localStorage.clear();
});

describe("MetaAccountDialog", () => {
	it("shows the OAuth sign-in as the default mode", () => {
		renderDialog();
		expect(
			screen.getByRole("button", { name: "Sign in with Meta" }),
		).toBeVisible();
		expect(screen.queryByLabelText("Environment variable")).toBeNull();
	});

	it("warns that subscription quotas are unofficial only for that sign-in", () => {
		renderDialog();
		expect(screen.getByText(/endpoint Meta does not document/)).toBeVisible();
		fireEvent.click(
			screen.getByRole("radio", { name: "Use an environment variable" }),
		);
		expect(screen.queryByText(/endpoint Meta does not document/)).toBeNull();
	});

	it("shows the user code and manual check while an attempt is active", () => {
		renderDialog({
			activeAttempt: {
				attemptId: "attempt-1",
				userCode: "ABCD-1234",
				verificationUrl: "https://auth.meta.com/device?code=ABCD-1234",
			},
		});
		expect(screen.getByText("ABCD-1234")).toBeVisible();
		const link = screen.getByRole("link", {
			name: "https://auth.meta.com/device?code=ABCD-1234",
		});
		expect(link).toBeVisible();
		expect(link).toHaveAttribute(
			"href",
			"https://auth.meta.com/device?code=ABCD-1234",
		);
		expect(screen.getByRole("button", { name: /I approved/ })).toBeVisible();
	});

	it("defaults the environment variable to META_API_KEY", async () => {
		const onSubmit = vi.fn().mockResolvedValue(true);
		render(
			<MetaAccountDialog
				open
				onOpenChange={vi.fn()}
				onSubmit={onSubmit}
				isPending={false}
				errorMessage={null}
				activeAttempt={null}
				isLoginPending={false}
				onBeginLogin={vi.fn().mockResolvedValue(null)}
				onPollLogin={vi.fn().mockResolvedValue(undefined)}
				onCancelLogin={vi.fn().mockResolvedValue(undefined)}
			/>,
		);
		fireEvent.click(
			screen.getByRole("radio", { name: "Use an environment variable" }),
		);
		expect(screen.getByLabelText("Environment variable")).toHaveValue(
			"META_API_KEY",
		);
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		expect(onSubmit).toHaveBeenCalledWith({
			kind: "environment",
			variableName: "META_API_KEY",
		});
	});

	it("masks a pasted key and does not persist it in browser storage", async () => {
		const onSubmit = vi.fn().mockResolvedValue(true);
		render(
			<MetaAccountDialog
				open
				onOpenChange={vi.fn()}
				onSubmit={onSubmit}
				isPending={false}
				errorMessage={null}
				activeAttempt={null}
				isLoginPending={false}
				onBeginLogin={vi.fn().mockResolvedValue(null)}
				onPollLogin={vi.fn().mockResolvedValue(undefined)}
				onCancelLogin={vi.fn().mockResolvedValue(undefined)}
			/>,
		);
		fireEvent.click(screen.getByRole("radio", { name: "Paste an API key" }));
		const key = screen.getByLabelText("API key");
		expect(key).toHaveAttribute("type", "password");
		fireEvent.change(key, { target: { value: "secret-meta-value" } });
		fireEvent.click(screen.getByRole("button", { name: "Add account" }));
		expect(onSubmit).toHaveBeenCalledWith({
			kind: "pasted",
			credential: "secret-meta-value",
		});
		expect(localStorage.length).toBe(0);
	});

	it("shows the add dialog in pt-BR", async () => {
		await i18n.changeLanguage("pt-BR");
		try {
			renderDialog();
			const dialog = screen.getByRole("dialog", {
				name: "Adicionar conta da Meta",
			});
			expect(dialog).toHaveTextContent("Entrar com a Meta (assinatura)");
			expect(dialog).toHaveTextContent("Usar variável de ambiente");
			expect(dialog).toHaveTextContent("Colar uma chave de API");
			expect(
				screen.getByRole("button", { name: "Cancelar" }),
			).toBeInTheDocument();
		} finally {
			await i18n.changeLanguage("en");
		}
	});
});
