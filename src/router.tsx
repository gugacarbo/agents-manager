// biome-ignore-all lint/style/noExcessiveLinesPerFile: The central route tree and shell are maintained together.
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
	createHashHistory,
	createRootRoute,
	createRoute,
	createRouter,
	Link,
	lazyRouteComponent,
	Outlet,
	type RouterHistory,
	redirect,
	useLocation,
	useNavigate,
} from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { AppUpdateBanner } from "@/components/shell/AppUpdateBanner";
import { BrandMark } from "@/components/shell/BrandMark";
import { DesktopTitleBar } from "@/components/shell/DesktopTitleBar";
import {
	RouteErrorFallback,
	RouteNotFoundFallback,
} from "@/components/shell/GlobalRouteFallback";
import { SidebarUsagePanel } from "@/components/shell/SidebarUsagePanel";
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
import { AppPreferencesMenu } from "@/features/app-settings";
import { ClaudeSidebarAccounts } from "@/features/claude-accounts";
import { FavoriteSidebarAccounts } from "@/features/coding-plans";
import { EnvironmentSwitcher } from "@/features/environments";
import { useAppUpdater } from "@/lib/hooks/use-app-updater";
import { isTauriRuntime } from "@/lib/ipc/agents";
import {
	appPreferencesQueryKey,
	getAppPreferences,
} from "@/lib/ipc/preferences";
import { agentKindSchema } from "@/lib/ipc/schemas";
import { toggleTrayMenu } from "@/lib/ipc/tray";
import { formatUpdateError } from "@/lib/ipc/updater";
import {
	clearDismissedUpdateIfObsolete,
	dismissUpdateVersion,
	getNavigationLinks,
	readDismissedUpdateVersion,
} from "@/lib/utils/navigation";
import {
	matchesShortcut,
	shouldIgnoreTrayShortcut,
} from "@/lib/utils/shortcut";

const navLink =
	"flex min-h-10 items-center gap-2.5 rounded-md px-2.5 text-sm font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground data-[section-active=true]:bg-selection data-[section-active=true]:text-selection-foreground group-data-[state=collapsed]/sidebar:md:min-h-9";
function RootLayout() {
	const { t } = useTranslation();
	const navigate = useNavigate();
	const queryClient = useQueryClient();
	const pathname = useLocation({ select: (location) => location.pathname });
	const desktop = isTauriRuntime();
	const [dismissedUpdateVersion, setDismissedUpdateVersion] = useState<
		string | null
	>(readDismissedUpdateVersion);
	const appUpdater = useAppUpdater(desktop);
	// Once the running app reaches/passes a dismissed version, that
	// dismissal is obsolete: drop the persisted key so future versions show.
	useEffect(() => {
		setDismissedUpdateVersion((previous) =>
			clearDismissedUpdateIfObsolete(appUpdater.currentVersion, previous),
		);
	}, [appUpdater.currentVersion]);
	const { data: preferences } = useQuery({
		queryKey: appPreferencesQueryKey,
		queryFn: getAppPreferences,
		enabled: desktop,
		staleTime: Number.POSITIVE_INFINITY,
		refetchOnWindowFocus: false,
	});
	const trayShortcut = preferences?.trayShortcut ?? null;
	useEffect(() => {
		if (!desktop || !trayShortcut) return;
		const handleKeyDown = (event: KeyboardEvent) => {
			// Never steal the combination inside editables/dialogs/recorder.
			if (shouldIgnoreTrayShortcut(event.target as never)) return;
			if (!matchesShortcut(event, trayShortcut)) return;
			event.preventDefault();
			void toggleTrayMenu();
		};
		window.addEventListener("keydown", handleKeyDown);
		return () => window.removeEventListener("keydown", handleKeyDown);
	}, [desktop, trayShortcut]);
	// Route change: reset inner scroll and focus `main` (except first mount).
	const scrollContainerRef = useRef<HTMLDivElement>(null);
	const previousPathnameRef = useRef(pathname);
	useEffect(() => {
		if (previousPathnameRef.current === pathname) return;
		previousPathnameRef.current = pathname;
		if (scrollContainerRef.current) scrollContainerRef.current.scrollTop = 0;
		document.getElementById("main-content")?.focus({ preventScroll: true });
	}, [pathname]);
	const section = pathname.split("/")[1];
	const activeSection =
		section === "accounts"
			? "/accounts"
			: section === "agents"
				? "/"
				: `/${section}`;
	const rawLinks = getNavigationLinks(desktop);
	const links = rawLinks.map(({ labelKey, ...link }) => ({
		...link,
		label: t(labelKey),
	}));
	const currentSection =
		links.find(({ to }) => to === activeSection) ??
		(section === "system-monitor"
			? { label: t("routes.systemmonitor") }
			: undefined);
	const isConfiguration =
		section === "agents" || pathname.startsWith("/projects/");
	const toolbarActions = (
		<CommandPalette
			navigationItems={links}
			onNavigate={(path) => void navigate({ to: path })}
			onRefreshAgents={() => {
				void queryClient.invalidateQueries(
					{ queryKey: agentsQueryKey },
					{ cancelRefetch: false },
				);
				void navigate({ to: "/" });
			}}
		/>
	);
	const breadcrumbLinkClass =
		"truncate rounded-sm transition-colors hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring";
	const breadcrumb = (
		<Breadcrumb>
			<BreadcrumbList className="min-w-0 flex-nowrap overflow-hidden whitespace-nowrap text-xs sm:gap-1.5">
				<BreadcrumbItem className="min-w-0 max-xl:hidden">
					<Link to="/" className={breadcrumbLinkClass}>
						{t("routes.workspace")}
					</Link>
				</BreadcrumbItem>
				{currentSection && (
					<>
						<BreadcrumbSeparator className="max-xl:hidden" />
						<BreadcrumbItem className="shrink-0">
							{isConfiguration ? (
								<Link to={activeSection} className={breadcrumbLinkClass}>
									{currentSection.label}
								</Link>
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
					className="workspace-shell overflow-x-hidden data-[desktop=true]:h-screen data-[desktop=true]:overflow-hidden"
					data-desktop={desktop}
				>
					<Button
						type="button"
						className="fixed -top-10 left-3 z-20 rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground focus:top-3"
						onClick={() => document.getElementById("main-content")?.focus()}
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
														aria-label={label}
														aria-current={
															to === activeSection ? "page" : undefined
														}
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
							<SidebarUsagePanel
								accounts={(compact) => (
									<>
										<ClaudeSidebarAccounts compact={compact} />
										<FavoriteSidebarAccounts compact={compact} />
									</>
								)}
								monitor={{
									onOpenHistory: () => void navigate({ to: "/system-monitor" }),
								}}
							/>
						) : null}
						<SidebarFooter className="flex p-2">
							<AppPreferencesMenu
								showTrayOption={desktop}
								environments={<EnvironmentSwitcher>{null}</EnvironmentSwitcher>}
							/>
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
								bundleFormat={appUpdater.update.bundleFormat}
								isInstalling={appUpdater.isInstalling}
								downloadProgress={appUpdater.downloadProgress}
								onInstall={() => {
									void appUpdater
										.installUpdate()
										.catch((err: unknown) =>
											toast.error(formatUpdateError(err, "install")),
										);
								}}
								onDismiss={() => {
									const v = appUpdater.update?.version ?? null;
									setDismissedUpdateVersion(v);
									dismissUpdateVersion(v);
								}}
							/>
						) : null}
						<div
							ref={scrollContainerRef}
							className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto overscroll-contain"
						>
							{desktop ? null : (
								<header className="workspace-toolbar-grid grid min-h-16 items-center border-b border-border px-3 py-2 sm:px-4 lg:px-6">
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

// Route pages load on demand so the first paint only ships the workspace shell.
const AiModelsPage = lazyRouteComponent(
	() => import("@/features/ai-models"),
	"AiModelsPage",
);
const AgentConfigsPage = lazyRouteComponent(
	() => import("@/features/configs"),
	"AgentConfigsPage",
);
const DiffDemoPage = lazyRouteComponent(
	() => import("@/features/diff"),
	"DiffDemoPage",
);
const LibraryPage = lazyRouteComponent(
	() => import("@/features/library"),
	"LibraryPage",
);
const McpsPage = lazyRouteComponent(
	() => import("@/features/mcps"),
	"McpsPage",
);
const ProjectsPage = lazyRouteComponent(
	() => import("@/features/projects"),
	"ProjectsPage",
);
const SystemMonitorPage = lazyRouteComponent(
	() => import("@/features/system-monitor"),
	"SystemMonitorPage",
);
const CodingPlansPage = lazyRouteComponent(
	() => import("@/features/coding-plans"),
	"CodingPlansPage",
);
const ServiceUsagePage = lazyRouteComponent(
	() => import("@/features/service-usage"),
	"ServiceUsagePage",
);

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
	beforeLoad: () => {
		if (isTauriRuntime()) throw redirect({ to: "/", replace: true });
	},
	component: DiffDemoPage,
});
const agentRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/agents/$agentKind",
	component: () => {
		const kind = agentKindSchema.safeParse(agentRoute.useParams().agentKind);
		return kind.success ? (
			<AgentConfigsPage agentKind={kind.data} />
		) : (
			<DefaultNotFound />
		);
	},
});
const aiModelsRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/ai-models",
	component: AiModelsPage,
});
const projectsRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/projects",
	component: () => <ProjectsPage preview={!isTauriRuntime()} />,
});
const projectAgentRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/projects/$projectId/agents/$agentKind",
	component: () => {
		const { projectId, agentKind } = projectAgentRoute.useParams();
		const kind = agentKindSchema.safeParse(agentKind);
		return kind.success ? (
			<AgentConfigsPage agentKind={kind.data} projectId={projectId} />
		) : (
			<DefaultNotFound />
		);
	},
});
const libraryRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/library",
	component: LibraryPage,
});
const mcpsRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/mcps",
	component: McpsPage,
});
function requireDesktop() {
	if (!isTauriRuntime()) throw redirect({ to: "/", replace: true });
}

const accountsRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/accounts",
	beforeLoad: requireDesktop,
	component: CodingPlansPage,
});
const claudeAccountsRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/accounts/claude",
	beforeLoad: requireDesktop,
	component: () => <CodingPlansPage initialProvider="claude" />,
});
const codexAccountsRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/accounts/codex",
	beforeLoad: requireDesktop,
	component: () => <CodingPlansPage initialProvider="codex" />,
});
const systemMonitorRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/system-monitor",
	beforeLoad: requireDesktop,
	component: SystemMonitorPage,
});
const serviceUsageRoute = createRoute({
	getParentRoute: () => rootRoute,
	path: "/service-usage",
	beforeLoad: requireDesktop,
	component: ServiceUsagePage,
});
const routeTree = rootRoute.addChildren([
	accountsRoute,
	claudeAccountsRoute,
	codexAccountsRoute,
	systemMonitorRoute,
	indexRoute,
	editorRoute,
	demoRoute,
	agentRoute,
	aiModelsRoute,
	serviceUsageRoute,
	projectsRoute,
	projectAgentRoute,
	libraryRoute,
	mcpsRoute,
]);

function DefaultNotFound() {
	const navigate = useNavigate();
	return <RouteNotFoundFallback onGoHome={() => void navigate({ to: "/" })} />;
}

export function createAppRouter(history?: RouterHistory) {
	return createRouter({
		routeTree,
		history: history ?? createHashHistory(),
		defaultNotFoundComponent: DefaultNotFound,
		defaultErrorComponent: RouteErrorFallback,
	});
}

import.meta.hot?.accept(() => window.location.reload());
