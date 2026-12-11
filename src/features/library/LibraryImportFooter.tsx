import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";

export function LibraryImportFooter({
	selectedCount,
	visibleCount,
	canSubmit,
	importing,
	onRunImport,
	onClose,
}: {
	selectedCount: number;
	visibleCount: number;
	canSubmit: boolean;
	importing: boolean;
	onRunImport: () => void;
	onClose: () => void;
}) {
	const { t } = useTranslation();
	return (
		<div className="flex flex-wrap items-center justify-between gap-2">
			<p className="text-xs text-muted-foreground">
				{selectedCount} selected · {visibleCount} shown
			</p>
			<div className="flex gap-2">
				<Button
					variant="outline"
					disabled={!canSubmit}
					onClick={() => void onRunImport()}
				>
					{importing ? <Spinner aria-hidden="true" /> : null}
					{importing ? "Importing…" : "Import selected"}
				</Button>
				<Button variant="outline" onClick={onClose}>
					{t("accounts.common.cancel")}
				</Button>
			</div>
		</div>
	);
}
