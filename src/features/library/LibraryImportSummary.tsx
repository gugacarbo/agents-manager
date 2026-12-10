import { useId } from "react";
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
	const id = useId();
	const failedItems =
		result?.results.filter((item) => item.status === "failed") ?? [];

	return (
		<div className="space-y-3">
			{hasDuplicates && (
				<Alert variant="destructive">
					<AlertTitle>Duplicate targets in selection</AlertTitle>
					<AlertDescription>
						Multiple selected items resolve to the same library item. Rename or
						deselect duplicates before importing.
					</AlertDescription>
				</Alert>
			)}

			{invalidRename && (
				<Alert variant="destructive">
					<AlertTitle>Invalid item name</AlertTitle>
					<AlertDescription>
						Provide a valid name for every selected item set to Rename.
					</AlertDescription>
				</Alert>
			)}

			{hasSelectedSecrets && (
				<Alert variant="destructive">
					<AlertTitle>Literal secrets detected</AlertTitle>
					<AlertDescription className="space-y-2">
						<p>
							One or more selected items contain literal secrets. Consider
							replacing them with {`\${VAR}`} placeholders after import.
						</p>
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
								I confirm storing literal secrets in the shared library.
							</Label>
						</div>
					</AlertDescription>
				</Alert>
			)}

			{result && (
				<Alert variant={result.failedCount > 0 ? "destructive" : "default"}>
					<AlertTitle>Import summary</AlertTitle>
					<AlertDescription>
						<p>
							Imported: {result.importedCount} · Overwritten:{" "}
							{result.overwrittenCount} · Skipped: {result.skippedCount} ·
							Failed: {result.failedCount}
						</p>
						{failedItems.length > 0 && (
							<ul className="list-disc space-y-1 pl-4">
								{failedItems.map((item) => (
									<li key={item.candidateId}>
										<span className="font-medium">{item.name}</span>:{" "}
										{item.error ? library.message(item.error) : "Import failed"}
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
