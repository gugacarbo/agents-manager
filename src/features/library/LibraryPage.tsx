import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
	EmptyState,
	ErrorState,
	LoadingState,
	PageShell,
	SplitWorkspace,
} from "@/components/patterns";
import { Button } from "@/components/ui/button";
import { environments, type SshEnvironment } from "@/lib/ipc/environments";
import {
	type LibraryItem,
	type LibrarySourceConfig,
	library,
} from "@/lib/ipc/library";
import { LibraryEditor } from "./LibraryEditor";
import { LibraryImportPanel } from "./LibraryImportPanel";
import { LibraryItemList } from "./LibraryItemList";
import { LibrarySourceDialog } from "./LibrarySourceDialog";
import { LibrarySync } from "./LibrarySync";
import { LibraryToolbar } from "./LibraryToolbar";
import {
	type CategoryFilter,
	filterLibraryItems,
	getSourceBadge,
	useIsDesktopWorkspace,
} from "./library-utils";

export function LibraryPage() {
	const { t } = useTranslation();
	const [items, setItems] = useState<LibraryItem[]>([]);
	const [source, setSource] = useState<LibrarySourceConfig | null>(null);
	const [sshEnvs, setSshEnvs] = useState<SshEnvironment[]>([]);
	const [loading, setLoading] = useState(true);
	const [error, setError] = useState("");
	const [selected, setSelected] = useState<LibraryItem | null>(null);
	const [editing, setEditing] = useState(false);
	const [importing, setImporting] = useState(false);
	const [sourceOpen, setSourceOpen] = useState(false);
	const [searchQuery, setSearchQuery] = useState("");
	const [categoryFilter, setCategoryFilter] = useState<CategoryFilter>("all");
	const isDesktop = useIsDesktopWorkspace();

	const refresh = useCallback(async () => {
		try {
			const [nextItems, nextSource, nextEnvs] = await Promise.all([
				library.list(),
				typeof library.getSource === "function"
					? library.getSource()
					: Promise.resolve(null),
				environments.list().catch(() => []),
			]);
			setItems(nextItems);
			setSource(nextSource);
			setSshEnvs(nextEnvs);
			setSelected((old) =>
				old ? (nextItems.find((item) => item.id === old.id) ?? null) : null,
			);
			setError("");
		} catch (err) {
			setError(library.message(err));
		} finally {
			setLoading(false);
		}
	}, []);

	useEffect(() => {
		void refresh();
	}, [refresh]);

	const filteredItems = useMemo(
		() => filterLibraryItems(items, categoryFilter, searchQuery),
		[items, categoryFilter, searchQuery],
	);
	const hasFilters = searchQuery.trim().length > 0 || categoryFilter !== "all";
	const sourceBadgeData = getSourceBadge(source, sshEnvs);
	const sourceBadge = sourceBadgeData
		? sourceBadgeData.labelKey === "library.sshsourcebadge"
			? t(sourceBadgeData.labelKey, {
					name: sourceBadgeData.name,
					path: sourceBadgeData.path,
				})
			: sourceBadgeData.labelKey === "library.localsourcebadge"
				? t(sourceBadgeData.labelKey, { path: sourceBadgeData.path })
				: t(sourceBadgeData.labelKey)
		: null;
	const sourceKey = source
		? `${source.kind}:${source.localPath ?? ""}:${source.sshEnvId ?? ""}:${source.remotePath ?? ""}`
		: "unknown";

	const primaryPane = (
		<LibraryItemList
			items={filteredItems}
			selectedId={selected?.id ?? null}
			hasFilters={hasFilters}
			embedded={isDesktop}
			onSelect={(item) => {
				setSelected(item);
				setEditing(false);
				setImporting(false);
			}}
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
			onImported={refresh}
		/>
	) : editing ? (
		<LibraryEditor
			key={`${sourceKey}:${selected?.id ?? "new"}`}
			item={selected}
			sourceConfig={source}
			onClose={() => setEditing(false)}
			onSaved={async () => {
				setEditing(false);
				await refresh();
			}}
		/>
	) : selected ? (
		<LibrarySync
			key={`${sourceKey}:${selected.id}`}
			item={selected}
			sourceIsSsh={source?.kind !== "local"}
			sshEnvs={sshEnvs}
			onEdit={() => setEditing(true)}
			onRefresh={refresh}
			onClose={() => setSelected(null)}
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
						onClick={() => setSourceOpen(true)}
					>
						{t("library.source")}
					</Button>
					<Button
						variant="outline"
						size="sm"
						onClick={() => {
							setSelected(null);
							setEditing(false);
							setImporting(true);
						}}
					>
						{t("library.pullfromagents")}
					</Button>
					<Button
						size="sm"
						onClick={() => {
							setSelected(null);
							setImporting(false);
							setEditing(true);
						}}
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
			<LibrarySourceDialog
				open={sourceOpen}
				onOpenChange={setSourceOpen}
				source={source}
				sshEnvs={sshEnvs}
				onSaved={refresh}
			/>
		</PageShell>
	);
}
