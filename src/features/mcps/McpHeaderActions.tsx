import { Search } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { TabsList, TabsTrigger } from "@/components/ui/tabs";
import type { AgentSummary } from "@/lib/ipc/schemas";

export interface McpScopeAgent {
	kind: AgentSummary["kind"];
	name: string;
}

interface McpHeaderActionsProps {
	scopeAgents: McpScopeAgent[];
	search: string;
	disabled?: boolean;
	preview?: boolean;
	onSearchChange: (value: string) => void;
	onAddServer: () => void;
}

export function McpHeaderActions({
	scopeAgents,
	search,
	disabled = false,
	preview = false,
	onSearchChange,
	onAddServer,
}: McpHeaderActionsProps) {
	const { t } = useTranslation();
	return (
		<div className="flex w-full min-w-0 flex-wrap items-center gap-2 sm:w-auto">
			<div className="w-full min-w-0 sm:w-auto">
				<TabsList
					aria-label={t("mcps.scopelabel")}
					className="max-w-full justify-start overflow-x-auto overflow-y-hidden"
				>
					<TabsTrigger value="global">{t("mcps.scopeglobal")}</TabsTrigger>
					{scopeAgents.map((agent) => (
						<TabsTrigger key={agent.kind} value={agent.kind}>
							{agent.name}
						</TabsTrigger>
					))}
				</TabsList>
			</div>
			<div className="relative min-w-0 flex-1 sm:w-64 sm:flex-none">
				<Search
					aria-hidden="true"
					className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
				/>
				<Input
					type="search"
					className="pl-8"
					aria-label={t("mcps.searchlabel")}
					placeholder={t("mcps.searchplaceholder")}
					value={search}
					disabled={disabled}
					onChange={(event) => onSearchChange(event.target.value)}
				/>
			</div>
			{preview ? (
				<Badge variant="muted" className="hidden shrink-0 sm:inline-flex">
					{t("mcps.sampledata")}
				</Badge>
			) : null}
			<Button variant="default" className="shrink-0" onClick={onAddServer}>
				{t("mcps.addserver")}
			</Button>
		</div>
	);
}
