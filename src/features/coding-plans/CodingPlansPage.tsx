import { RefreshCw, UserPlus } from "lucide-react";
import { useState } from "react";
import { ActionToolbar, PageShell } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import {
	ClaudeAccountsSection,
	useClaudeAccounts,
} from "@/features/claude-accounts";
import {
	CodexAccountsSection,
	useCodexAccounts,
} from "@/features/codex-accounts";

type Provider = "all" | "claude" | "codex";
const providers = [
	{ id: "all", label: "All providers" },
	{ id: "claude", label: "Claude" },
	{ id: "codex", label: "Codex" },
] as const;

export function CodingPlansPage({
	initialProvider = "all",
}: {
	initialProvider?: Provider;
}) {
	const [provider, setProvider] = useState<Provider>(initialProvider);
	const overview = provider === "all";
	const claude = useClaudeAccounts();
	const codex = useCodexAccounts();
	function refresh() {
		if (provider !== "codex" && !claude.isBusy && claude.state)
			claude.refreshQuotas(null);
		if (provider !== "claude" && !codex.isBusy && !codex.isLoading)
			codex.refreshAll();
	}
	return (
		<PageShell
			title="Coding plans"
			width="wide"
			className="space-y-4"
			headerClassName="border-0 pb-0 [&_h1]:text-2xl"
			toolbar={
				<ActionToolbar
					className="[&>*:last-child]:ml-auto"
					start={
						<div className="flex flex-wrap gap-1">
							{providers.map((item) => (
								<Button
									key={item.id}
									variant={provider === item.id ? "secondary" : "ghost"}
									aria-pressed={provider === item.id}
									onClick={() => setProvider(item.id)}
								>
									{item.label}
								</Button>
							))}
						</div>
					}
					end={
						<>
							<Button
								variant="outline"
								disabled={
									provider === "claude"
										? claude.isBusy || !claude.state
										: provider === "codex"
											? codex.isBusy || codex.isLoading
											: (claude.isBusy || !claude.state) &&
												(codex.isBusy || codex.isLoading)
								}
								onClick={refresh}
							>
								<RefreshCw aria-hidden="true" />
								Refresh quotas
							</Button>
							{!overview && (
								<Button
									disabled={
										provider === "claude"
											? claude.isBusy || !claude.state
											: codex.isBusy || codex.isLoading
									}
									onClick={
										provider === "claude"
											? claude.addAccount
											: () => void codex.beginLogin()
									}
								>
									<UserPlus aria-hidden="true" />
									Add account
								</Button>
							)}
						</>
					}
				/>
			}
		>
			<div hidden={provider === "codex"}>
				<ClaudeAccountsSection accountState={claude} overview={overview} />
			</div>
			<div hidden={provider === "claude"}>
				<CodexAccountsSection accountState={codex} overview={overview} />
			</div>
		</PageShell>
	);
}
