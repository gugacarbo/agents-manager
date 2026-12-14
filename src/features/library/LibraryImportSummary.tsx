import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { type LibraryImportResult, library } from "@/lib/ipc/library";

interface LibraryImportSummaryProps {
	hasDuplicates: boolean;
	invalidRename: boolean;
	hasSelectedSecrets: boolean;
	confirmSecrets: boolean;
	onConfirmSecretsChange: (confirmed: boolean) => void;
	result: LibraryImportResult | null;
}

export function LibraryImportSummary({
	hasDuplicates,
	invalidRename,
	hasSelectedSecrets,
	confirmSecrets,
	onConfirmSecretsChange,
	result,
}: LibraryImportSummaryProps) {
	const { t } = useTranslation();
	const id = useId();
	const failedItems =
		result?.results.filter((item) => item.status === "failed") ?? [];

	return (
		<div className="space-y-3">
			{hasDuplicates && (
				<Alert variant="destructive">
					<AlertTitle>{t("library.duplicatetargetsinselection")}</AlertTitle>
					<AlertDescription>
						{t("library.multipleselecteditemsresolveto")}
					</AlertDescription>
				</Alert>
			)}

			{invalidRename && (
				<Alert variant="destructive">
					<AlertTitle>{t("library.invaliditemname")}</AlertTitle>
					<AlertDescription>
						{t("library.provideavalidnamefor")}
					</AlertDescription>
				</Alert>
			)}

			{hasSelectedSecrets && (
				<Alert variant="destructive">
					<AlertTitle>{t("library.literalsecretsdetected")}</AlertTitle>
					<AlertDescription className="space-y-2">
						<p>{t("library.secretsimportwarning", { example: "${VAR}" })}</p>
						<div className="flex items-start gap-2">
							<Checkbox
								id={`${id}-confirm-secrets`}
								checked={confirmSecrets}
								onCheckedChange={(checked) =>
									onConfirmSecretsChange(checked === true)
								}
							/>
							<Label
								htmlFor={`${id}-confirm-secrets`}
								className="cursor-pointer font-normal text-foreground"
							>
								{t("library.iconfirmstoringliteralsecrets")}
							</Label>
						</div>
					</AlertDescription>
				</Alert>
			)}

			{result && (
				<Alert variant={result.failedCount > 0 ? "destructive" : "default"}>
					<AlertTitle>{t("library.importsummary")}</AlertTitle>
					<AlertDescription>
						<p>
							{t("library.importsummarycounts", {
								imported: result.importedCount,
								overwritten: result.overwrittenCount,
								skipped: result.skippedCount,
								failed: result.failedCount,
							})}
						</p>
						{failedItems.length > 0 && (
							<ul className="list-disc space-y-1 pl-4">
								{failedItems.map((item) => (
									<li key={item.candidateId}>
										<span className="font-medium">{item.name}</span>:{" "}
										{item.error
											? library.message(item.error)
											: t("library.importfaileditem")}
									</li>
								))}
							</ul>
						)}
					</AlertDescription>
				</Alert>
			)}
		</div>
	);
}
