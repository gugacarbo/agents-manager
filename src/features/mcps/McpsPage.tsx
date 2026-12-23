import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ErrorState, PageShell } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import { Tabs, TabsContent } from "@/components/ui/tabs";
import { useIsWideLayout } from "@/hooks/use-wide-layout";
import type { AgentSummary } from "@/lib/ipc/schemas";
import { UnsavedGuard } from "@/lib/unsaved/UnsavedGuard";
import { useDirtyGuard, useGuardedLayout } from "@/lib/unsaved/use-dirty-guard";
import { McpCatalog } from "./McpCatalog";
import { McpDetail } from "./McpDetail";
import { McpHeaderActions, type McpScopeAgent } from "./McpHeaderActions";
import { McpWorkspace } from "./McpWorkspace";
import { buildCatalog, filterCatalog } from "./mcp-data";
import { useMcps } from "./use-mcps";

type EditorMode =
	| { kind: "new"; draft: number }
	| { kind: "server"; name: string }
	| null;
type ScopeTab = "global" | AgentSummary["kind"];

export function McpsPage() {
	const { t } = useTranslation();
	const wideViewport = useIsWideLayout();
	const mcps = useMcps();
	const guard = useDirtyGuard();
	const isWide = useGuardedLayout(wideViewport, guard);
	const detailRef = useRef<HTMLDivElement>(null);
	const [search, setSearch] = useState("");
	const [mode, setMode] = useState<EditorMode>(null);
	const [selectedDestinationId, setSelectedDestinationId] = useState("");
	const [scope, setScope] = useState<ScopeTab>("global");

	const destinations = mcps.snapshot?.destinations ?? [];
	const scopeAgents = useMemo<McpScopeAgent[]>(() => {
		const seen = new Map<AgentSummary["kind"], string>();
		for (const destination of destinations) {
			if (!seen.has(destination.agent)) {
				seen.set(destination.agent, destination.agentName);
			}
		}
		return [...seen.entries()].map(([kind, name]) => ({ kind, name }));
	}, [destinations]);
	const activeScope: ScopeTab =
		scope === "global" || scopeAgents.some((agent) => agent.kind === scope)
			? scope
			: "global";
	const scopedDestinations = useMemo(() => {
		if (activeScope === "global") {
			return destinations.filter(
				(destination) => destination.scope === "global",
			);
		}
		return destinations.filter(
			(destination) => destination.agent === activeScope,
		);
	}, [destinations, activeScope]);
	const catalog = useMemo(
		() =>
			buildCatalog(
				scopedDestinations,
				activeScope === "global" ? mcps.library : [],
			),
		[scopedDestinations, activeScope, mcps.library],
	);
	const entries = useMemo(
		() => filterCatalog(catalog, search),
		[catalog, search],
	);
	const requestedName =
		mode?.kind === "server" && catalog.some((entry) => entry.name === mode.name)
			? mode.name
			: null;
	const selectedName =
		requestedName ?? (mode?.kind === "new" ? null : (catalog[0]?.name ?? null));
	const editorOpen = mode?.kind === "new" || selectedName !== null;
	const activeEntry =
		mode?.kind === "new" || selectedName === null
			? null
			: (catalog.find((entry) => entry.name === selectedName) ?? null);
	const showWorkspace =
		Boolean(mcps.snapshot) &&
		(entries.length > 0 || catalog.length > 0 || mode?.kind === "new");

	// Pin the default selection: a refresh that adds a server sorting first
	// must not swap the editor, and its draft, for another one.
	useEffect(() => {
		if (mode === null && selectedName !== null) {
			setMode({ kind: "server", name: selectedName });
		}
	}, [mode, selectedName]);

	function startNew() {
		guard.requestAction(() => {
			setMode((current) => ({
				kind: "new",
				draft: current?.kind === "new" ? current.draft + 1 : 0,
			}));
			setSearch("");
		});
	}

	function selectServer(name: string) {
		// Stacked layout: the editor sits below the catalog.
		const reveal = () =>
			requestAnimationFrame(() =>
				detailRef.current?.scrollIntoView?.({ block: "start" }),
			);
		if (name === selectedName) {
			if (!isWide) reveal();
			return;
		}
		guard.requestAction(() => {
			setMode({ kind: "server", name });
			if (!isWide) reveal();
		});
	}

	function handleScopeChange(value: string) {
		if (
			value !== "global" &&
			!scopeAgents.some((agent) => agent.kind === value)
		) {
			return;
		}
		guard.requestAction(() => {
			setScope(value as ScopeTab);
			setMode(null);
			setSearch("");
			setSelectedDestinationId("");
		});
	}

	function handleSavedName(name: string) {
		setMode({ kind: "server", name });
	}

	const catalogPane = (
		<McpCatalog
			scope={activeScope === "global" ? "global" : "agent"}
			entries={entries}
			selectedName={selectedName}
			hasSearch={search.trim().length > 0}
			onSelect={selectServer}
			onClearSearch={() => setSearch("")}
		/>
	);

	const detailPane = (
		<McpDetail
			key={mode?.kind === "new" ? `new-${mode.draft}` : "server"}
			scope={activeScope === "global" ? "global" : "agent"}
			entry={activeEntry}
			names={catalog.map((entry) => entry.name)}
			destinations={scopedDestinations}
			selectedDestinationId={selectedDestinationId}
			pending={mcps.pending}
			onSelectDestination={(id) =>
				guard.requestAction(() => setSelectedDestinationId(id))
			}
			onDirtyChange={guard.setDirty}
			onSaveGlobal={mcps.saveGlobal}
			onRemoveGlobal={mcps.removeGlobal}
			onSaveDestination={mcps.saveDestination}
			onRemoveDestination={mcps.removeFromDestination}
			onSavedName={handleSavedName}
		/>
	);

	return (
		<Tabs
			value={activeScope}
			onValueChange={handleScopeChange}
			className="gap-0"
		>
			<PageShell
				compact
				width="wide"
				title={t("mcps.title")}
				actions={
					<McpHeaderActions
						scopeAgents={scopeAgents}
						search={search}
						disabled={mcps.loading}
						preview={Boolean(mcps.snapshot?.preview)}
						onSearchChange={setSearch}
						onAddServer={startNew}
					/>
				}
			>
				<TabsContent value={activeScope} className="space-y-4">
					{mcps.libraryError ? (
						<ErrorState
							message={mcps.libraryError}
							action={
								<Button variant="outline" onClick={mcps.retryLibrary}>
									{t("mcps.tryagain")}
								</Button>
							}
						/>
					) : null}
					{mcps.actionError ? (
						<ErrorState
							message={mcps.actionError}
							action={
								mcps.conflict ? (
									<Button variant="outline" onClick={() => void mcps.reload()}>
										{t("mcps.reload")}
									</Button>
								) : undefined
							}
						/>
					) : null}
					<McpWorkspace
						loading={mcps.loading}
						error={mcps.error}
						onRetry={mcps.retry}
						noAgents={mcps.snapshot?.agents.length === 0}
						showWorkspace={showWorkspace}
						isWide={isWide}
						editorOpen={editorOpen}
						detailRef={detailRef}
						catalog={catalogPane}
						detail={detailPane}
					/>
					<UnsavedGuard
						guard={guard}
						description={t("mcps.discarddescription")}
					/>
				</TabsContent>
			</PageShell>
		</Tabs>
	);
}
