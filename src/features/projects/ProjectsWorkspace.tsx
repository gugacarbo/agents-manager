import { useQuery } from "@tanstack/react-query";
import { ArrowLeft, Folder, ListMinus, Search } from "lucide-react";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { SplitWorkspace } from "@/components/patterns";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ProjectMcps } from "@/features/mcps";
import { useIsWideLayout } from "@/hooks/use-wide-layout";
import { getHomeDirectory } from "@/lib/ipc/home";
import type { Project } from "@/lib/ipc/projects";
import { fishPath, homeRelativePath } from "@/lib/utils/fish-path";
import { cn } from "@/lib/utils/utils";
import { ProjectAgentConfigurations } from "./ProjectAgentConfigurations";

interface ProjectsWorkspaceProps {
	items: Project[];
	selected: Project;
	onSelect: (id: string) => void;
	search: string;
	onSearch: (value: string) => void;
	onRemove: (id: string) => void;
	pending: boolean;
}

export function ProjectsWorkspace({
	items,
	selected,
	onSelect,
	search,
	onSearch,
	onRemove,
	pending,
}: ProjectsWorkspaceProps) {
	const { t } = useTranslation();
	const wide = useIsWideLayout();
	const home = useQuery({
		queryKey: ["home-directory"],
		queryFn: async () => (await getHomeDirectory()) ?? null,
		staleTime: Infinity,
	});
	const detailRef = useRef<HTMLElement>(null);
	const headingRef = useRef<HTMLHeadingElement>(null);
	const catalogRef = useRef<HTMLElement>(null);
	const [searchOpen, setSearchOpen] = useState(false);
	const searchRef = useRef<HTMLInputElement>(null);
	const filtered = items.filter((item) =>
		`${item.name} ${item.rootPath}`
			.toLocaleLowerCase()
			.includes(search.trim().toLocaleLowerCase()),
	);

	const catalog = (
		<section
			ref={catalogRef}
			tabIndex={-1}
			aria-label={t("projects.registeredprojects")}
			className="min-w-0"
		>
			<div className="flex items-center justify-between gap-2 border-b border-border px-4 py-3">
				<h2 className="text-sm font-semibold">
					{t("projects.registeredprojects")}
				</h2>
				<div className="flex items-center gap-1">
					<span className="text-xs tabular-nums text-muted-foreground">
						{t("projects.projectcount", { count: items.length })}
					</span>
					{items.length <= 6 && (
						<Button
							variant="ghost"
							size="icon-sm"
							aria-label={t("projects.searchprojects")}
							aria-expanded={searchOpen}
							onClick={() => {
								if (searchOpen) onSearch("");
								setSearchOpen(!searchOpen);
								if (!searchOpen)
									requestAnimationFrame(() => searchRef.current?.focus());
							}}
						>
							<Search aria-hidden="true" />
						</Button>
					)}
				</div>
			</div>
			{(items.length > 6 || searchOpen) && (
				<div className="border-b border-border p-3">
					<Input
						ref={searchRef}
						aria-label={t("projects.searchprojects")}
						placeholder={t("projects.searchprojects")}
						value={search}
						onChange={(event) => onSearch(event.target.value)}
					/>
				</div>
			)}
			<ul className="divide-y divide-border">
				{filtered.map((item) => (
					<li
						key={item.id}
						data-highlighted={item.id === selected.id || undefined}
					>
						<Button
							variant="ghost"
							aria-current={item.id === selected.id ? "true" : undefined}
							className={cn(
								"h-auto w-full justify-start gap-3 rounded-none px-4 py-3 text-left whitespace-normal focus-visible:ring-inset",
								"aria-current:bg-selection aria-current:text-selection-foreground",
							)}
							onClick={() => {
								onSelect(item.id);
								if (!wide)
									requestAnimationFrame(() => {
										headingRef.current?.focus({ preventScroll: true });
										detailRef.current?.scrollIntoView?.({ block: "start" });
									});
							}}
						>
							<Folder className="text-muted-foreground" aria-hidden="true" />
							<span className="min-w-0 space-y-1">
								<span className="block wrap-anywhere font-medium">
									{item.name}
								</span>
								<span
									title={item.rootPath}
									className="block font-mono text-xs font-normal text-muted-foreground wrap-anywhere"
								>
									<span aria-hidden="true">
										{fishPath(item.rootPath, home.data ?? undefined)}
									</span>
									<span className="sr-only">{item.rootPath}</span>
								</span>
								{!item.available && (
									<Badge variant="muted">
										{t("accounts.status.unavailable")}
									</Badge>
								)}
							</span>
						</Button>
					</li>
				))}
			</ul>
			{filtered.length === 0 && (
				<div className="space-y-2 p-4">
					<p className="text-sm text-muted-foreground">
						{t("projects.nosearchresults")}
					</p>
					<Button
						variant="outline"
						size="sm"
						onClick={() => {
							onSearch("");
							searchRef.current?.focus();
						}}
					>
						{t("projects.clearsearch")}
					</Button>
				</div>
			)}
		</section>
	);

	const detail = (
		<section
			ref={detailRef}
			className="min-w-0 space-y-6 p-5 sm:p-6"
			aria-label={t("projects.projectdetails")}
		>
			{!wide && (
				<Button
					variant="ghost"
					size="sm"
					onClick={() => {
						catalogRef.current?.focus({ preventScroll: true });
						catalogRef.current?.scrollIntoView?.({ block: "start" });
					}}
				>
					<ArrowLeft aria-hidden="true" />
					{t("projects.backtoprojects")}
				</Button>
			)}
			<div className="flex flex-wrap items-start justify-between gap-4">
				<div className="min-w-0 flex-1 space-y-1">
					<h2
						ref={headingRef}
						tabIndex={-1}
						className="text-lg font-semibold wrap-anywhere"
					>
						{selected.name}
					</h2>
					<p
						title={selected.rootPath}
						className="font-mono text-xs text-muted-foreground wrap-anywhere"
					>
						{homeRelativePath(selected.rootPath, home.data ?? undefined)}
					</p>
				</div>
				<Button
					variant="ghost"
					size="sm"
					disabled={pending}
					onClick={() => onRemove(selected.id)}
				>
					<ListMinus aria-hidden="true" />
					{t("projects.removefromlist")}
				</Button>
			</div>
			{selected.available && (
				<ProjectMcps key={selected.id} projectId={selected.id} />
			)}
			{selected.available && (
				<ProjectAgentConfigurations projectId={selected.id} />
			)}
		</section>
	);

	if (wide) {
		return (
			<SplitWorkspace
				defaultPrimarySize={32}
				minPrimarySize={22}
				maxPrimarySize={45}
				primary={catalog}
				secondary={detail}
			/>
		);
	}
	return (
		<div className="space-y-4">
			<div className="overflow-hidden rounded-xl border border-border bg-card">
				{catalog}
			</div>
			<div className="rounded-xl border border-border bg-card">{detail}</div>
		</div>
	);
}
