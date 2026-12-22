import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { seriesClass } from "./model-providers";

export function ModelChartControls({
	axis,
	setAxis,
	series,
	provider,
	setProvider,
}: {
	axis: "cost" | "speed";
	setAxis: (value: "cost" | "speed") => void;
	series: string[];
	provider: string;
	setProvider: (name: string) => void;
}) {
	const { t } = useTranslation();
	return (
		<>
			<fieldset
				className="flex flex-wrap gap-2"
				aria-label={t("aiModels.horizontalAxis")}
			>
				{(["cost", "speed"] as const).map((value) => (
					<Button
						key={value}
						size="sm"
						variant={axis === value ? "secondary" : "outline"}
						aria-pressed={axis === value}
						onClick={() => setAxis(value)}
					>
						{t(`aiModels.${value}`)}
					</Button>
				))}
			</fieldset>
			<fieldset
				className="mt-3 flex flex-wrap gap-2"
				aria-label={t("aiModels.provider")}
			>
				{series.map((name) => (
					<Button
						key={name}
						size="sm"
						variant={provider === name ? "secondary" : "outline"}
						aria-pressed={provider === name}
						onClick={() => setProvider(provider === name ? "" : name)}
					>
						<span
							className={`size-2.5 rounded-full ${seriesClass(name, series, "bg")}`}
						/>
						{name}
					</Button>
				))}
				<span className="inline-flex items-center gap-2 px-2 py-1 text-xs text-muted-foreground">
					<span className="size-2.5 rounded-full bg-chart-other" />
					{t("aiModels.otherProviders")}
				</span>
			</fieldset>
		</>
	);
}
