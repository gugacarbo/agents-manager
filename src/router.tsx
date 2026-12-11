import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
	createHashHistory,
	createRootRoute,
	createRoute,
	createRouter,
	Link,
	Outlet,
	type RouterHistory,
	redirect,
	useLocation,
	useNavigate,
} from "@tanstack/react-router";
import {
	FileCode2,
	FolderOpen,
	LayoutGrid,
	Library,
	Users,
} from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { AppPreferencesMenu } from "@/components/shell/AppPreferencesMenu";
import { AppUpdateBanner } from "@/components/shell/AppUpdateBanner";
import { BrandMark } from "@/components/shell/BrandMark";
import { DesktopTitleBar } from "@/components/shell/DesktopTitleBar";
import {
	RouteErrorFallback,
	RouteNotFoundFallback,
} from "@/components/shell/GlobalRouteFallback";
import { ThemeProvider } from "@/components/shell/ThemeProvider";
import {
	Breadcrumb,
	BreadcrumbItem,
	BreadcrumbList,
	BreadcrumbPage,
	BreadcrumbSeparator,
} from "@/components/ui/breadcrumb";
import { Button } from "@/components/ui/button";
import { CommandPalette } from "@/components/ui/command-palette";
import {
	Sidebar,
	SidebarContent,
	SidebarFooter,
	SidebarGroup,
	SidebarGroupLabel,
	SidebarHeader,
	SidebarInset,
	SidebarMenu,
	SidebarMenuItem,
	SidebarMenuLabel,
	SidebarProvider,
	SidebarTrigger,
} from "@/components/ui/sidebar";
import { Toaster } from "@/components/ui/sonner";
import {
	Tooltip,
	TooltipContent,
	TooltipProvider,
	TooltipTrigger,
} from "@/components/ui/tooltip";
import { AgentsPage, agentsQueryKey } from "@/features/agents";
import { ClaudeSidebarAccounts } from "@/features/claude-accounts";
import {
	CodingPlansPage,
	FavoriteSidebarAccounts,
} from "@/features/coding-plans";
import { AgentConfigsPage } from "@/features/configs";
import { DiffDemoPage } from "@/features/diff";
import { LibraryPage } from "@/features/library";
import { ProjectsPage } from "@/features/projects";
import { useAppUpdater } from "@/lib/hooks/use-app-updater";
import { isTauriRuntime } from "@/lib/ipc/agents";
import {
	appPreferencesQueryKey,
	getAppPreferences,
} from "@/lib/ipc/preferences";
import { agentKindSchema } from "@/lib/ipc/schemas";
import { toggleTrayMenu } from "@/lib/ipc/tray";
import { formatUpdateError } from "@/lib/ipc/updater";
import { matchesShortcut } from "@/lib/utils/shortcut";

const navLink =
	"flex min-h-10 items-center gap-2.5 rounded-md px-2.5 text-sm font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground data-[section-active=true]:bg-selection data-[section-active=true]:text-selection-foreground group-data-[state=collapsed]/sidebar:md:min-h-9";

const navigation = [
	{ to: "/", label: "Agents", icon: LayoutGrid },
	{ to: "/projects", label: "Projects", icon: FolderOpen },
	{ to: "/library", label: "Library", icon: Library },
] as const;

function RootLayout() {
	const { t } = useTranslation();
	const [compactFavorites, setCompactFavorites] = useState(() => {
		try {
			return localStorage.getItem("favorite-limits-compact") === "true";
		} catch {
			return false;
		}
	});
	function toggleFavoriteLimits() {
		const next = !compactFavorites;
		setCompactFavorites(next);
		try {
			localStorage.setItem("favorite-limits-compact", String(next));
		} catch {
			/* Session state remains available. */
		}
	}
	const navigate = useNavigate();
	const queryClient = useQueryClient();
	const pathname = useLocation({ select: (location) => location.pathname });
	const desktop = isTauriRuntime();
	const [dismissedUpdateVersion, setDismissedUpdateVersion] = useState<
		string | null
	>(null);
	const appUpdater = useAppUpdater(desktop);
	const { data: preferences } = useQuery({
		queryKey: appPreferencesQueryKey,
		queryFn: getAppPreferences,
		enabled: desktop,
	});
	const trayShortcut = preferences?.trayShortcut ?? null;

	useEffect(() => {
		if (!desktop || !trayShortcut) return;
		const handleKeyDown = (event: KeyboardEvent) => {
			if (document.querySelector('[data-shortcut-recorder="true"]')) return;
			if (!matchesShortcut(event, trayShortcut)) return;
			event.preventDefault();
			void toggleTrayMenu();
		};
		window.addEventListener("keydown", handleKeyDown);
		return () => window.removeEventListener("keydown", handleKeyDown);
	}, [desktop, trayShortcut]);
	const section = pathname.split("/")[1];
	const activeSection =
		section === "accounts"
			? "/accounts"
			: section === "agents"
				? "/"
				: `/${section}`;
	const links = desktop
		? ([
				...navigation,
				{ to: "/accounts", label: "Coding plans", icon: Users },
			] as const)
		: ([
				...navigation,
				{ to: "/demo", label: "Diff demo", icon: FileCode2 },
			] as const);
	const currentSection = links.find(({ to }) => to === activeSection);
	const isConfiguration =
		section === "agents" || pathname.startsWith("/projects/");

	const toolbarActions = (
		<>
			<CommandPalette
				showDemo={!desktop}
				onNavigate={(path) => {
					void navigate({ to: path });
				}}
				onRefreshAgents={() => {
					void queryClient.invalidateQueries(
						{ queryKey: agentsQueryKey },
						{ cancelRefetch: false },
					);
					void navigate({ to: "/" });
				}}
			/>
		</>
	);

	const breadcrumb = (
		<Breadcrumb>
			<BreadcrumbList className="text-xs sm:gap-1.5">
				<BreadcrumbItem>{t("routes.workspace")}</BreadcrumbItem>
				{currentSection && (
					<>
						<BreadcrumbSeparator />
						<BreadcrumbItem>
							{isConfiguration ? (
								<span>{currentSection.label}</span>
							) : (
								<BreadcrumbPage className="font-medium">
									{currentSection.label}
								</BreadcrumbPage>
							)}
						</BreadcrumbItem>
					</>
				)}
				{isConfiguration && (
					<>
						<BreadcrumbSeparator />
						<BreadcrumbItem>
							<BreadcrumbPage className="font-medium">
								{t("routes.configuration")}
							</BreadcrumbPage>
						</BreadcrumbItem>
					</>
				)}
			</BreadcrumbList>
		</Breadcrumb>
	);

	return (
		<ThemeProvider>
			<TooltipProvider>
				<SidebarProvider
					className="workspace-shell data-[desktop=true]:h-screen data-[desktop=true]:overflow-hidden"
					data-desktop={desktop}
				>
					<Button
						type="button"
						className="sr-only z-20 rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground focus:not-sr-only focus:fixed focus:top-3 focus:left-3"
						onClick={() => {
							document.getElementById("main-content")?.focus();
						}}
					>
						{t("routes.skiptocontent")}
					</Button>
					<Sidebar>
						<SidebarHeader data-tauri-drag-region={desktop ? "" : undefined}>
							<BrandMark className="pointer-events-none size-8 shrink-0" />
							<SidebarMenuLabel className="pointer-events-none text-sm font-semibold tracking-tight">
								{t("app.name")}
							</SidebarMenuLabel>
						</SidebarHeader>
						<SidebarContent aria-label={t("routes.primarynavigation")}>
							<SidebarGroup>
								<SidebarGroupLabel>{t("routes.workspace")}</SidebarGroupLabel>
								<SidebarMenu>
									{links.map(({ to, label, icon: Icon }) => (
										<SidebarMenuItem key={to}>
											<Tooltip>
												<TooltipTrigger asChild>
													<Link
														to={to}
														activeOptions={{ exact: true }}
														data-section-active={to === activeSection}
														className={navLink}
													>
														<Icon
															className="size-4 shrink-0"
															aria-hidden="true"
														/>
														<SidebarMenuLabel>{label}</SidebarMenuLabel>
													</Link>
												</TooltipTrigger>
												<TooltipContent side="right">{label}</TooltipContent>
											</Tooltip>
										</SidebarMenuItem>
									))}
								</SidebarMenu>
							</SidebarGroup>
						</SidebarContent>
						{desktop ? (
							<div
								data-testid="favorite-sidebar-groups"
								data-compact={compactFavorites}
								className={
									compactFavorites
										? "hidden shrink-0 flex-wrap pb-2 md:has-[section]:flex"
										: "hidden shrink-0 pb-2 md:has-[section]:block"
								}
							>
								<Button
									size="sm"
									className="h-3 w-full rounded-none border-t border-sidebar-border p-0"
									variant="ghost"
									aria-label={
										compactFavorites
											? "Expand favorite limits"
											: "Collapse favorite limits"
									}
									aria-expanded={!compactFavorites}
									onClick={toggleFavoriteLimits}
								/>
								<ClaudeSidebarAccounts compact={compactFavorites} />
								<FavoriteSidebarAccounts compact={compactFavorites} />
							</div>
						) : null}
						<SidebarFooter className="flex p-2">
							<AppPreferencesMenu showTrayOption={desktop} />
						</SidebarFooter>
					</Sidebar>
					<SidebarInset>
						{desktop ? (
							<DesktopTitleBar
								leading={<SidebarTrigger />}
								breadcrumb={breadcrumb}
								actions={toolbarActions}
								offsetSidebar
							/>
						) : null}
						{desktop &&
						appUpdater.update &&
						dismissedUpdateVersion !== appUpdater.update.version ? (
							<AppUpdateBanner
								version={appUpdater.update.version}
								isInstalling={appUpdater.isInstalling}
								downloadProgress={appUpdater.downloadProgress}
								onInstall={() => {
									void appUpdater.installUpdate().catch((error: unknown) => {
										toast.error(formatUpdateError(error));
									});
								}}
								onDismiss={() =>
									setDismissedUpdateVersion(appUpdater.update?.version ?? null)
								}
							/>
						) : null}
						<div className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
							{desktop ? null : (
								<header className="workspace-toolbar-grid grid min-h-16 items-center border-b border-border px-4 py-2 sm:px-8 lg:px-12">
									<div className="flex min-w-0 items-center gap-2 overflow-hidden whitespace-nowrap text-xs text-muted-foreground sm:text-sm">
										<SidebarTrigger className="mr-1" />
										{breadcrumb}
									</div>
									<div className="flex items-center gap-2">
										{toolbarActions}
									</div>
								</header>
							)}
							<main
								id="main-content"
								tabIndex={-1}
								data-compact-top={section === "accounts" ? true : undefined}
								className="mx-auto max-w-7xl px-4 py-7 focus-visible:-outline-offset-2 data-[compact-top=true]:pt-4 sm:px-8 sm:py-9 lg:px-12 lg:py-11"
							>
								<Outlet />
							</main>
						</div>
					</SidebarInset>
				</SidebarProvider>
			</TooltipProvider>
			<Toaster />
		</ThemeProvider>
	);
}

const rootRoute = createRootRoute({ component: RootLayout });
const indexRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/",
	component: AgentsPage,
});
const editorRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/editor",
	beforeLoad: () => {
		throw redirect({ to: "/", replace: true });
	},
});
const demoRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/demo",
	component: DiffDemoPage,
});
const agentRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/agents/$agentKind",
	component: AgentRoute,
});
function AgentRoute() {
	const { agentKind } = agentRoute.useParams();
	const kind = agentKindSchema.safeParse(agentKind);
	return kind.success ? (
		<AgentConfigsPage agentKind={kind.data} />
	) : (
		<DefaultNotFound />
	);
}
const projectsRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/projects",
	component: () => <ProjectsPage preview={!isTauriRuntime()} />,
});
const projectAgentRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/projects/$projectId/agents/$agentKind",
	component: ProjectAgentRoute,
});
function ProjectAgentRoute() {
	const { projectId, agentKind } = projectAgentRoute.useParams();
	const kind = agentKindSchema.safeParse(agentKind);
	return kind.success ? (
		<AgentConfigsPage agentKind={kind.data} projectId={projectId} />
	) : (
		<DefaultNotFound />
	);
}
const libraryRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/library",
	component: LibraryPage,
});
const accountsRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/accounts",
	beforeLoad: () => {
		if (!isTauriRuntime()) throw redirect({ to: "/", replace: true });
	},
	component: CodingPlansPage,
});
const claudeAccountsRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/accounts/claude",
	beforeLoad: () => {
		if (!isTauriRuntime()) throw redirect({ to: "/", replace: true });
	},
	component: () => <CodingPlansPage initialProvider="claude" />,
});
const codexAccountsRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/accounts/codex",
	beforeLoad: () => {
		if (!isTauriRuntime()) throw redirect({ to: "/", replace: true });
	},
	component: () => <CodingPlansPage initialProvider="codex" />,
});
const routeTree = rootRoute.addChildren([
	accountsRoute,
	claudeAccountsRoute,
	codexAccountsRoute,
	indexRoute,
	editorRoute,
	demoRoute,
	agentRoute,
	projectsRoute,
	projectAgentRoute,
	libraryRoute,
]);

function DefaultNotFound() {
	const navigate = useNavigate();
	return (
		<RouteNotFoundFallback
			onGoHome={() => {
				void navigate({ to: "/" });
			}}
		/>
	);
}

export function createAppRouter(history?: RouterHistory) {
	return createRouter({
		routeTree,
		history: history ?? createHashHistory(),
		defaultNotFoundComponent: DefaultNotFound,
		defaultErrorComponent: RouteErrorFallback,
	});
}

if (import.meta.hot) {
	import.meta.hot.accept(() => {
		window.location.reload();
	});
}
