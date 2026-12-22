import { ChartScatter, ListFilter, Table2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { ActionToolbar } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import {
	Popover,
	PopoverContent,
	PopoverTrigger,
} from "@/components/ui/popover";
import { Switch } from "@/components/ui/switch";

export function ModelToolbar({
	query,
	setQuery,
	providers,
	provider,
	setProvider,
	view,
	setView,
	completeOnly,
	setCompleteOnly,
	groupEfforts,
	setGroupEfforts,
}: {
	query: string;
	setQuery: (value: string) => void;
	providers: string[];
	provider: string;
	setProvider: (value: string) => void;
	view: "chart" | "table";
	setView: (value: "chart" | "table") => void;
	completeOnly: boolean;
	setCompleteOnly: (value: boolean) => void;
	groupEfforts: boolean;
	setGroupEfforts: (value: boolean) => void;
}) {
	const { t } = useTranslation();
	return (
		<ActionToolbar
			surface="card"
			start={
				<>
					<Input
						className="w-full sm:max-w-xs"
						aria-label={t("aiModels.search")}
						placeholder={t("aiModels.search")}
						value={query}
						onChange={(e) => setQuery(e.target.value)}
					/>
					<select
						className="min-h-9 rounded-md border border-input bg-card px-3 text-sm"
						aria-label={t("aiModels.provider")}
						value={provider}
						onChange={(e) => setProvider(e.target.value)}
					>
						<option value="">{t("aiModels.allProviders")}</option>
						{providers.map((p) => (
							<option key={p}>{p}</option>
						))}
					</select>
					<Popover>
						<PopoverTrigger asChild>
							<Button
								variant={completeOnly ? "secondary" : "outline"}
								size="sm"
							>
								<ListFilter className="size-4" />
								{t("aiModels.filters")}
							</Button>
						</PopoverTrigger>
						<PopoverContent align="start">
							<label
								htmlFor="ai-models-complete"
								className="flex items-center gap-2 text-sm"
							>
								<Checkbox
									id="ai-models-complete"
									checked={completeOnly}
									onCheckedChange={(checked) =>
										setCompleteOnly(checked === true)
									}
								/>
								{t("aiModels.completeMetrics")}
							</label>
						</PopoverContent>
					</Popover>
				</>
			}
			end={
				<div className="flex flex-wrap items-center gap-3">
					<div className="flex items-center gap-2 text-sm text-muted-foreground">
						<Switch
							checked={groupEfforts}
							onCheckedChange={setGroupEfforts}
							aria-label={t("aiModels.groupEfforts")}
						/>
						<span>{t("aiModels.groupEfforts")}</span>
					</div>
					<fieldset className="flex gap-1" aria-label={t("aiModels.view")}>
						<Button
							size="sm"
							variant={view === "chart" ? "secondary" : "outline"}
							aria-pressed={view === "chart"}
							onClick={() => setView("chart")}
						>
							<ChartScatter className="size-4" />
							{t("aiModels.chartView")}
						</Button>
						<Button
							size="sm"
							variant={view === "table" ? "secondary" : "outline"}
							aria-pressed={view === "table"}
							onClick={() => setView("table")}
						>
							<Table2 className="size-4" />
							{t("aiModels.table")}
						</Button>
					</fieldset>
				</div>
			}
		/>
	);
}
