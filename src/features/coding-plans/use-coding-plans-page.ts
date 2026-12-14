import { useEffect, useState } from "react";
import { useClaudeAccounts } from "@/features/claude-accounts";
import { useCodexAccounts } from "@/features/codex-accounts";
import { useMetaAccounts } from "@/features/meta-accounts";
import { useOpenRouterAccounts } from "@/features/openrouter-accounts";
import { usePlatonAccounts } from "@/features/platon-accounts";
import {
	removeFavoriteAccounts,
	useFavoriteAccounts,
} from "@/lib/hooks/favorite-accounts";

export type ProviderId = "claude" | "codex" | "platon" | "meta" | "openrouter";
export type Provider = "all" | "favorites" | ProviderId;
export const providers = [
	{ id: "favorites", labelKey: "codingPlans.favorites" },
	{ id: "all", labelKey: "codingPlans.allProviders" },
	{ id: "claude", label: "Claude" },
	{ id: "codex", label: "Codex" },
	{ id: "platon", label: "Platon" },
	{ id: "meta", label: "Meta" },
	{ id: "openrouter", label: "OpenRouter" },
] as const;

/**
 * State and actions for `CodingPlansPage`: provider selection, per-provider
 * account hooks (gated on visibility), orphan-favorite pruning, refresh and
 * add-account dispatch. Extracted from the page component to keep it under
 * the component-size guard; behaviour is unchanged.
 */
export function useCodingPlansPage(initialProvider: Provider = "favorites") {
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
	// Hidden sections stay mounted (`hidden`), so gate each provider hook on
	// visibility like OpenRouter already was. A disabled observer does not
	// stop the shared queryKey when the sidebar/tray mounts the same key in
	// this window (Claude switcher state, favorite sidebar/tray accounts):
	// TanStack keeps fetching for the enabled observer, which is intended.
	const claude = useClaudeAccounts(visible("claude"));
	const codex = useCodexAccounts(visible("codex"));
	const platon = usePlatonAccounts(visible("platon"));
	const meta = useMetaAccounts(visible("meta"));
	const openRouter = useOpenRouterAccounts(visible("openrouter"));
	const [openRouterDialogOpen, setOpenRouterDialogOpen] = useState(false);
	const canRefreshOpenRouter =
		!openRouter.busy && openRouter.accounts.length > 0;
	const [providerDialogOpen, setProviderDialogOpen] = useState(false);
	const [platonDialogOpen, setPlatonDialogOpen] = useState(false);
	const [metaDialogOpen, setMetaDialogOpen] = useState(false);
	// Prune favorites that point at accounts no longer present in a loaded
	// provider list (deleted/disconnected accounts), once that provider's
	// query has actually loaded successfully.
	useEffect(() => {
		const orphans: string[] = [];
		const collect = (prefix: string, validIds: string[]) => {
			for (const key of favorites) {
				if (
					key.startsWith(`${prefix}:`) &&
					!validIds.includes(key.slice(prefix.length + 1))
				)
					orphans.push(key);
			}
		};
		if (!claude.isLoading && !claude.isError && claude.state)
			collect(
				"claude",
				claude.state.accounts.map((account) => account.uuid),
			);
		if (!codex.isLoading && !codex.isError)
			collect(
				"codex",
				codex.accounts.map((account) => account.id),
			);
		if (!platon.isLoading && !platon.isError)
			collect(
				"platon",
				platon.accounts.map((account) => account.id),
			);
		if (!meta.isLoading && !meta.isError)
			collect(
				"meta",
				meta.accounts.map((account) => account.id),
			);
		if (openRouter.query.isSuccess)
			collect(
				"openrouter",
				openRouter.accounts.map((account) => account.id),
			);
		if (orphans.length > 0) removeFavoriteAccounts(orphans);
	}, [claude, codex, meta, openRouter, platon, favorites]);
	function refresh() {
		if (visible("claude") && !claude.isBusy) {
			if (claude.state) claude.refreshQuotas(null);
			else claude.retry();
		}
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
		// Without a loaded state, refresh acts as retry for Claude, so it
		// stays available after a failed load (but not while still pending).
		claude: claude.state ? claude.isBusy : claude.isLoading,
		codex: codex.isBusy || codex.isLoading,
		platon: platon.isBusy || platon.isLoading,
		meta: meta.isBusy || meta.isLoading,
		openrouter: !canRefreshOpenRouter,
	};
	const refreshDisabled =
		provider === "all" || provider === "favorites"
			? Object.values(unavailable).every(Boolean)
			: unavailable[provider];
	const addUnavailable =
		provider === "claude"
			? claude.isBusy || !claude.state
			: unavailable[provider as ProviderId];
	const addDisabled = !overview && provider !== "openrouter" && addUnavailable;
	return {
		provider,
		setProvider,
		overview,
		favorites,
		visible,
		claude,
		codex,
		platon,
		meta,
		openRouter,
		openRouterDialogOpen,
		setOpenRouterDialogOpen,
		providerDialogOpen,
		setProviderDialogOpen,
		platonDialogOpen,
		setPlatonDialogOpen,
		metaDialogOpen,
		setMetaDialogOpen,
		refresh,
		addSelectedProvider,
		addAccount,
		refreshDisabled,
		addDisabled,
	};
}
