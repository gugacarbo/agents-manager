import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
	EmptyState,
	ErrorState,
	LoadingState,
	PageShell,
	SplitWorkspace,
} from "@/components/patterns";
import { Button } from "@/components/ui/button";
import { environments, environmentsQueryKey } from "@/lib/ipc/environments";
import {
	library,
	libraryItemsQueryKey,
	librarySourceQueryKey,
} from "@/lib/ipc/library";
import { UnsavedGuard } from "@/lib/unsaved/UnsavedGuard";
import { useDirtyGuard, useGuardedLayout } from "@/lib/unsaved/use-dirty-guard";
import { LibraryEditor } from "./LibraryEditor";
import { LibraryImportPanel } from "./LibraryImportPanel";
import { LibraryItemList } from "./LibraryItemList";
import { LibrarySourceDialog } from "./LibrarySourceDialog";
import { LibrarySync } from "./LibrarySync";
import { LibraryToolbar } from "./LibraryToolbar";
import {
	type CategoryFilter,
	filterLibraryItems,
	formatSourceBadge,
	getSourceKey,
	useIsDesktopWorkspace,
} from "./library-utils";

export function LibraryPage() {
	const { t } = useTranslation();
	const queryClient = useQueryClient();
	const [selectedId, setSelectedId] = useState<string | null>(null);
	const [editing, setEditing] = useState(false);
	const [importing, setImporting] = useState(false);
	const [sourceOpen, setSourceOpen] = useState(false);
	const [searchQuery, setSearchQuery] = useState("");
	const [categoryFilter, setCategoryFilter] = useState<CategoryFilter>("all");
	const wideViewport = useIsDesktopWorkspace();
	const guard = useDirtyGuard();
	const isDesktop = useGuardedLayout(wideViewport, guard);
	const [newDraft, setNewDraft] = useState(0);

	const itemsQuery = useQuery({
		queryKey: libraryItemsQueryKey,
		queryFn: library.list,
		staleTime: 30_000,
	});
	const sourceQuery = useQuery({
		queryKey: librarySourceQueryKey,
		queryFn: library.getSource,
		staleTime: 30_000,
	});
	const envsQuery = useQuery({
		queryKey: environmentsQueryKey,
		queryFn: environments.list,
		staleTime: 30_000,
	});

	const items = itemsQuery.data ?? [];
	const source = sourceQuery.data ?? null;
	const sshEnvs = envsQuery.data ?? [];
	const loading =
		itemsQuery.isPending || sourceQuery.isPending || envsQuery.isPending;
	const queryError = itemsQuery.error ?? sourceQuery.error;
	const error = queryError ? library.message(queryError) : "";

	const selected = useMemo(
		() =>
			selectedId
				? (items.find((item) => item.id === selectedId) ?? null)
				: null,
		[items, selectedId],
	);

	const refresh = useCallback(async () => {
		await Promise.all([
			queryClient.invalidateQueries({ queryKey: libraryItemsQueryKey }),
			queryClient.invalidateQueries({ queryKey: librarySourceQueryKey }),
			queryClient.invalidateQueries({ queryKey: environmentsQueryKey }),
		]);
	}, [queryClient]);

	const filteredItems = useMemo(
		() => filterLibraryItems(items, categoryFilter, searchQuery),
		[items, categoryFilter, searchQuery],
	);
	const hasFilters = searchQuery.trim().length > 0 || categoryFilter !== "all";
	const sourceBadge = formatSourceBadge(t, source, sshEnvs);
	const sourceKey = getSourceKey(source);

	const primaryPane = (
		<LibraryItemList
			items={filteredItems}
			selectedId={selected?.id ?? null}
			hasFilters={hasFilters}
			embedded={isDesktop}
			onSelect={(item) =>
				guard.requestAction(() => {
					setSelectedId(item.id);
					setEditing(false);
					setImporting(false);
				})
			}
			onClearFilters={() => {
				setSearchQuery("");
				setCategoryFilter("all");
			}}
		/>
	);

	const secondaryPane = importing ? (
		<LibraryImportPanel
			key={sourceKey}
			onClose={() => setImporting(false)}
			onImported={async () => {}}
		/>
	) : editing ? (
		<LibraryEditor
			key={`${sourceKey}:${selected?.id ?? `new-${newDraft}`}`}
			item={selected}
			sourceConfig={source}
			onClose={() => guard.requestAction(() => setEditing(false))}
			onDirtyChange={guard.setDirty}
			onSaved={async () => {
				setEditing(false);
			}}
		/>
	) : selected ? (
		<LibrarySync
			key={`${sourceKey}:${selected.id}`}
			item={selected}
			sourceIsSsh={source?.kind !== "local"}
			sshEnvs={sshEnvs}
			onEdit={() => setEditing(true)}
			onRefresh={async () => {}}
			onClose={() => setSelectedId(null)}
		/>
	) : (
		<div className={isDesktop ? "p-4" : undefined}>
			<EmptyState
				className={isDesktop ? "border-dashed bg-background" : undefined}
				title={t("library.selectanitem")}
				description={t("library.selectanitemdescription")}
			/>
		</div>
	);

	return (
		<PageShell
			width="wide"
			title={t("library.library")}
			description={t("library.librarysubtitle")}
			actions={
				<div className="flex flex-wrap items-center gap-2">
					<Button
						variant="outline"
						size="sm"
						onClick={() => guard.requestAction(() => setSourceOpen(true))}
					>
						{t("library.source")}
					</Button>
					<Button
						variant="outline"
						size="sm"
						onClick={() =>
							guard.requestAction(() => {
								setSelectedId(null);
								setEditing(false);
								setImporting(true);
							})
						}
					>
						{t("library.pullfromagents")}
					</Button>
					<Button
						size="sm"
						onClick={() =>
							guard.requestAction(() => {
								setSelectedId(null);
								setImporting(false);
								setEditing(true);
								setNewDraft((draft) => draft + 1);
							})
						}
					>
						{t("library.newitem")}
					</Button>
				</div>
			}
			toolbar={
				<LibraryToolbar
					searchQuery={searchQuery}
					categoryFilter={categoryFilter}
					sourceBadge={sourceBadge}
					filteredCount={filteredItems.length}
					totalCount={items.length}
					hasFilters={hasFilters}
					onSearchChange={setSearchQuery}
					onCategoryChange={setCategoryFilter}
				/>
			}
		>
			{loading ? (
				<LoadingState message={t("library.loadinglibrary")} />
			) : error ? (
				<ErrorState
					title={t("library.couldnotloadlibrary")}
					message={error}
					action={
						<Button variant="outline" size="sm" onClick={() => void refresh()}>
							{t("library.tryagain")}
						</Button>
					}
				/>
			) : items.length === 0 && !importing && !editing ? (
				<EmptyState
					title={t("library.nolibraryitemsyet")}
					description={t("library.nolibraryitemsyetdescription")}
				/>
			) : isDesktop ? (
				<SplitWorkspace
					defaultPrimarySize={38}
					minPrimarySize={24}
					maxPrimarySize={55}
					primary={primaryPane}
					secondary={<div className="p-4">{secondaryPane}</div>}
				/>
			) : (
				<div className="space-y-4">
					{primaryPane}
					{secondaryPane}
				</div>
			)}
			<UnsavedGuard guard={guard} />
			<LibrarySourceDialog
				open={sourceOpen}
				onOpenChange={setSourceOpen}
				source={source}
				sshEnvs={sshEnvs}
				onSaved={async () => {}}
			/>
		</PageShell>
	);
}
