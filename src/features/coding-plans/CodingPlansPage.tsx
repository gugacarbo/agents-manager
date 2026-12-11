import { RefreshCw, UserPlus } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ActionToolbar, PageShell } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import {
	ClaudeAccountsSection,
	useClaudeAccounts,
} from "@/features/claude-accounts";
import {
	CodexAccountsSection,
	useCodexAccounts,
} from "@/features/codex-accounts";
import { MetaAccountsSection, useMetaAccounts } from "@/features/meta-accounts";
import {
	OpenRouterAccountsSection,
	OpenRouterAddDialog,
	useOpenRouterAccounts,
} from "@/features/openrouter-accounts";
import {
	PlatonAccountsSection,
	usePlatonAccounts,
} from "@/features/platon-accounts";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";

type ProviderId = "claude" | "codex" | "platon" | "meta" | "openrouter";
type Provider = "all" | "favorites" | ProviderId;
const providers = [
	{ id: "favorites", label: "Favorites" },
	{ id: "all", label: "All providers" },
	{ id: "claude", label: "Claude" },
	{ id: "codex", label: "Codex" },
	{ id: "platon", label: "Platon" },
	{ id: "meta", label: "Meta" },
	{ id: "openrouter", label: "OpenRouter" },
] as const;

export function CodingPlansPage({
	initialProvider = "favorites",
}: {
	initialProvider?: Provider;
}) {
	const { t } = useTranslation();
	const [provider, setProvider] = useState<Provider>(initialProvider);
	const overview = provider === "all" || provider === "favorites";
	const favorites = useFavoriteAccounts();
	function visible(id: ProviderId) {
		return (
			provider === "all" ||
			provider === id ||
			(provider === "favorites" &&
				favorites.some((key) => key.startsWith(`${id}:`)))
		);
	}
	const claude = useClaudeAccounts({ polling: true });
	const codex = useCodexAccounts();
	const platon = usePlatonAccounts();
	const meta = useMetaAccounts();
	const openRouter = useOpenRouterAccounts(visible("openrouter"));
	const [openRouterDialogOpen, setOpenRouterDialogOpen] = useState(false);
	const canRefreshOpenRouter =
		!openRouter.busy && openRouter.accounts.length > 0;
	const [providerDialogOpen, setProviderDialogOpen] = useState(false);
	const [platonDialogOpen, setPlatonDialogOpen] = useState(false);
	const [metaDialogOpen, setMetaDialogOpen] = useState(false);
	function refresh() {
		if (provider === "favorites") return;
		if (visible("claude") && !claude.isBusy && claude.state)
			claude.refreshQuotas(null);
		if (visible("codex") && !codex.isBusy && !codex.isLoading)
			codex.refreshAll();
		if (visible("platon") && !platon.isBusy && !platon.isLoading)
			void platon.refreshAll();
		if (visible("meta") && !meta.isBusy && !meta.isLoading)
			void meta.refreshAll();
		if (visible("openrouter") && canRefreshOpenRouter)
			void openRouter.refresh(openRouter.accounts.map((account) => account.id));
	}
	function addSelectedProvider(selected: ProviderId) {
		setProviderDialogOpen(false);
		if (selected === "claude") void claude.addAccount();
		if (selected === "codex") void codex.beginLogin();
		if (selected === "platon") setPlatonDialogOpen(true);
		if (selected === "meta") setMetaDialogOpen(true);
		if (selected === "openrouter") setOpenRouterDialogOpen(true);
	}
	function addAccount() {
		if (overview) setProviderDialogOpen(true);
		else addSelectedProvider(provider as ProviderId);
	}
	const unavailable = {
		claude: claude.isBusy || !claude.state,
		codex: codex.isBusy || codex.isLoading,
		platon: platon.isBusy || platon.isLoading,
		meta: meta.isBusy || meta.isLoading,
		openrouter: !canRefreshOpenRouter,
	};
	const refreshDisabled =
		provider === "favorites" ||
		(provider === "all"
			? Object.values(unavailable).every(Boolean)
			: unavailable[provider]);
	const addDisabled =
		!overview &&
		provider !== "openrouter" &&
		unavailable[provider as ProviderId];
	return (
		<PageShell
			title={t("codingPlans.codingplans")}
			width="wide"
			className="space-y-4"
			headerClassName="border-0 pb-0 [&_h1]:text-2xl"
			toolbar={
				<ActionToolbar
					className="items-start [&>*:last-child]:ml-auto"
					start={
						<div className="flex flex-wrap gap-1">
							{providers.map((item) => (
								<div key={item.id} className="flex items-center">
									<Button
										size="sm"
										variant={provider === item.id ? "secondary" : "ghost"}
										aria-pressed={provider === item.id}
										onClick={() => setProvider(item.id)}
									>
										{item.label}
									</Button>
								</div>
							))}
						</div>
					}
					end={
						<>
							<Button
								size="sm"
								variant="outline"
								disabled={refreshDisabled}
								onClick={refresh}
							>
								<RefreshCw aria-hidden="true" />
								{t("accounts.claude.trayHeader.refreshQuotas")}
							</Button>
							<Button size="sm" disabled={addDisabled} onClick={addAccount}>
								<UserPlus aria-hidden="true" />
								{t("codingPlans.addaccount")}
							</Button>
						</>
					}
				/>
			}
		>
			{provider === "favorites" && favorites.length === 0 && (
				<p className="text-sm text-muted-foreground">
					{t("accounts.claude.tray.noFavorites")}
				</p>
			)}
			<div hidden={!visible("claude")}>
				<ClaudeAccountsSection
					accountState={claude}
					overview={overview}
					favoritesOnly={provider === "favorites"}
				/>
			</div>
			<div hidden={!visible("codex")}>
				<CodexAccountsSection
					accountState={codex}
					overview={overview}
					favoritesOnly={provider === "favorites"}
				/>
			</div>
			<div hidden={!visible("platon")}>
				<PlatonAccountsSection
					accountState={platon}
					favoritesOnly={provider === "favorites"}
					addDialogOpen={platonDialogOpen}
					onAddDialogOpenChange={setPlatonDialogOpen}
					overview={overview}
				/>
			</div>
			<div hidden={!visible("meta")}>
				<MetaAccountsSection
					accountState={meta}
					favoritesOnly={provider === "favorites"}
					addDialogOpen={metaDialogOpen}
					onAddDialogOpenChange={setMetaDialogOpen}
					overview={overview}
				/>
			</div>
			{visible("openrouter") && (
				<OpenRouterAccountsSection
					state={openRouter}
					overview={overview}
					favoritesOnly={provider === "favorites"}
				/>
			)}
			<OpenRouterAddDialog
				open={openRouterDialogOpen}
				onOpenChange={setOpenRouterDialogOpen}
				onAdded={openRouter.save}
			/>
			<Dialog open={providerDialogOpen} onOpenChange={setProviderDialogOpen}>
				<DialogContent>
					<DialogHeader>
						<DialogTitle>{t("codingPlans.chooseprovider")}</DialogTitle>
						<DialogDescription>
							{t("codingPlans.selectwhichaccounttoadd")}
						</DialogDescription>
					</DialogHeader>
					<div className="grid gap-2">
						{providers
							.filter(
								(
									item,
								): item is Extract<
									(typeof providers)[number],
									{ id: ProviderId }
								> => item.id !== "all" && item.id !== "favorites",
							)
							.map((item) => (
								<Button
									key={item.id}
									variant="outline"
									onClick={() => addSelectedProvider(item.id)}
								>
									{item.label}
								</Button>
							))}
					</div>
					<DialogFooter>
						<Button
							variant="outline"
							onClick={() => setProviderDialogOpen(false)}
						>
							{t("accounts.common.cancel")}
						</Button>
					</DialogFooter>
				</DialogContent>
			</Dialog>
		</PageShell>
	);
}
