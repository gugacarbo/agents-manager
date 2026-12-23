import { RefreshCw, UserPlus } from "lucide-react";
import { useTranslation } from "react-i18next";
import { ActionToolbar, EmptyState, PageShell } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { ClaudeAccountsSection } from "@/features/claude-accounts";
import { CodexAccountsSection } from "@/features/codex-accounts";
import { MetaAccountsSection } from "@/features/meta-accounts";
import {
	OpenRouterAccountsSection,
	OpenRouterAddDialog,
} from "@/features/openrouter-accounts";
import { PlatonAccountsSection } from "@/features/platon-accounts";
import { AccountRegistryNotices } from "./AccountRegistryNotices";
import { DesktopCloseDialog } from "./DesktopCloseDialog";
import { QuotaMeaningCaption } from "./QuotaMeaningCaption";
import {
	type Provider,
	type ProviderId,
	providers,
	useCodingPlansPage,
} from "./use-coding-plans-page";

export function CodingPlansPage({
	initialProvider = "favorites",
}: {
	initialProvider?: Provider;
}) {
	const { t } = useTranslation();
	const {
		provider,
		setProvider,
		overview,
		favorites,
		visible,
		claude,
		desktopClose,
		cancelDesktopClose,
		confirmDesktopClose,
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
	} = useCodingPlansPage(initialProvider);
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
										{"labelKey" in item ? t(item.labelKey) : item.label}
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
			<AccountRegistryNotices />
			{provider === "favorites" && favorites.length === 0 && (
				<EmptyState
					title={t("accounts.claude.tray.noFavorites")}
					description={t("accounts.claude.tray.noFavoritesHint")}
				/>
			)}
			<div hidden={!visible("claude")}>
				<QuotaMeaningCaption provider="claude" />
				<ClaudeAccountsSection
					accountState={claude}
					overview={overview}
					favoritesOnly={provider === "favorites"}
				/>
			</div>
			<div hidden={!visible("codex")}>
				<QuotaMeaningCaption provider="codex" />
				<CodexAccountsSection
					accountState={codex}
					overview={overview}
					favoritesOnly={provider === "favorites"}
				/>
			</div>
			<div hidden={!visible("platon")}>
				<QuotaMeaningCaption provider="platon" />
				<PlatonAccountsSection
					accountState={platon}
					favoritesOnly={provider === "favorites"}
					addDialogOpen={platonDialogOpen}
					onAddDialogOpenChange={setPlatonDialogOpen}
					overview={overview}
				/>
			</div>
			<div hidden={!visible("meta")}>
				<QuotaMeaningCaption provider="meta" />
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
			<DesktopCloseDialog
				action={desktopClose}
				onCancel={cancelDesktopClose}
				onConfirm={confirmDesktopClose}
			/>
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
