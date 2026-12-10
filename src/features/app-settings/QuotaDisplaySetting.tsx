import { toast } from "sonner";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import {
	type QuotaDisplay,
	setQuotaDisplay,
	useQuotaDisplay,
} from "@/lib/hooks/quota-display";

export function QuotaDisplaySetting() {
	const quotaDisplay = useQuotaDisplay();
	return (
		<section aria-labelledby="quota-heading" className="space-y-3">
			<h2
				id="quota-heading"
				className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
			>
				Quota display
			</h2>
			<div className="flex items-center justify-between gap-4 rounded-lg border border-border bg-card p-4">
				<div>
					<p className="text-sm font-medium">Show quota as</p>
					<p className="mt-1 text-sm text-muted-foreground">
						Choose how usage is displayed across services.
					</p>
				</div>
				<Select
					value={quotaDisplay}
					onValueChange={(value) => {
						try {
							setQuotaDisplay(value as QuotaDisplay);
						} catch {
							toast.error("Could not save quota display preference.");
						}
					}}
				>
					<SelectTrigger aria-label="Show quota as" className="w-40">
						<SelectValue />
					</SelectTrigger>
					<SelectContent>
						<SelectItem value="service">Service default</SelectItem>
						<SelectItem value="used">Used</SelectItem>
						<SelectItem value="remaining">Remaining</SelectItem>
					</SelectContent>
				</Select>
			</div>
		</section>
	);
}
