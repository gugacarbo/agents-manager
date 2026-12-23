import { Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { ActionToolbar } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import type { SystemMonitorStorageInfo } from "@/lib/ipc/system-monitor-schema";
import { formatBytes, formatDecimal } from "@/lib/utils/system-monitor-format";
import {
	isRangeAvailable,
	RETENTION_OPTIONS,
	TIME_RANGES,
} from "./system-monitor-charts";

export interface SystemMonitorToolbarProps {
	rangeSecs: number;
	onRangeChange: (rangeSecs: number) => void;
	storageInfo: SystemMonitorStorageInfo | undefined;
	locale: string;
	retentionPending: boolean;
	clearPending: boolean;
	onRetentionChange: (days: number) => void;
	onClearClick: () => void;
}

/** Range, retention, storage summary, and clear-history toolbar for `/system-monitor`. */
export function SystemMonitorToolbar({
	rangeSecs,
	onRangeChange,
	storageInfo,
	locale,
	retentionPending,
	clearPending,
	onRetentionChange,
	onClearClick,
}: SystemMonitorToolbarProps) {
	const { t } = useTranslation();

	return (
		<ActionToolbar
			surface="card"
			ariaLabel={t("systemMonitor.page.rangeLabel")}
			start={
				<fieldset className="m-0 flex flex-wrap items-center gap-1 border-0 p-0">
					<legend className="sr-only">
						{t("systemMonitor.page.rangeLabel")}
					</legend>
					{TIME_RANGES.filter((range) =>
						isRangeAvailable(range.secs, storageInfo?.retentionDays),
					).map((range) => (
						<Button
							key={range.key}
							size="sm"
							variant={rangeSecs === range.secs ? "secondary" : "ghost"}
							aria-pressed={rangeSecs === range.secs}
							onClick={() => onRangeChange(range.secs)}
						>
							{t(range.labelKey)}
						</Button>
					))}
				</fieldset>
			}
			end={
				<>
					{storageInfo ? (
						<span className="text-xs text-muted-foreground tabular-nums">
							{t("systemMonitor.storage.summary", {
								samples: formatDecimal(storageInfo.sampleCount, locale, 0),
								size: formatBytes(storageInfo.dbSizeBytes, locale),
							})}
						</span>
					) : null}
					<Select
						value={String(storageInfo?.retentionDays ?? 7)}
						onValueChange={(value) => {
							const days = Number(value);
							if (
								!Number.isFinite(days) ||
								days === storageInfo?.retentionDays
							) {
								return;
							}
							onRetentionChange(days);
						}}
						disabled={retentionPending || !storageInfo}
					>
						<SelectTrigger
							size="sm"
							aria-label={t("systemMonitor.storage.retentionLabel")}
						>
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							{RETENTION_OPTIONS.map((days) => (
								<SelectItem key={days} value={String(days)}>
									{t("systemMonitor.storage.days", { count: days })}
								</SelectItem>
							))}
						</SelectContent>
					</Select>
					<Button
						variant="outline"
						size="sm"
						disabled={clearPending}
						onClick={onClearClick}
					>
						<Trash2 className="size-4" aria-hidden="true" />
						{t("systemMonitor.storage.clearButton")}
					</Button>
				</>
			}
		/>
	);
}
