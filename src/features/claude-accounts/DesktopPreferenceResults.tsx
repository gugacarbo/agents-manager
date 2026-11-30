import { Button } from "@/components/ui/button";
import type {
	DesktopPreferenceApply,
	DesktopPreferenceUndo,
} from "@/lib/claude-accounts";

type DestinationResult = DesktopPreferenceApply["destinations"][number];
export type PreferenceResult = {
	operationId: string;
	referenceId: string;
	destination: DestinationResult;
	undo?: DesktopPreferenceUndo;
};

const statusLabels: Record<DestinationResult["status"], string> = {
	applied: "Applied",
	rolled_back: "Rolled back",
	recovery_pending: "Recovery pending",
	rejected: "Rejected",
};

export function PreferenceResults({
	results,
	disabled,
	profileName,
	onRetry,
	onUndo,
}: {
	results: PreferenceResult[];
	disabled: boolean;
	profileName: (id: string) => string;
	onRetry: (result: PreferenceResult) => void;
	onUndo: (result: PreferenceResult) => void;
}) {
	if (!results.length) return null;
	return (
		<section aria-label="Preference results" className="space-y-2">
			<h3 className="font-medium">Preference results</h3>
			<ul className="space-y-2">
				{results.map((result) => {
					const {
						destination: {
							destinationId,
							status,
							applied,
							stale,
							conflicts,
							reason,
						},
						operationId,
						undo,
					} = result;
					const name = profileName(destinationId);
					return (
						<li
							key={JSON.stringify([operationId, destinationId])}
							className="space-y-1 rounded-md border border-border p-3 break-words"
						>
							<p className="font-medium">{name}</p>
							<p>{statusLabels[status]}</p>
							{reason ? <p>{reason}</p> : null}
							{applied.length ? <p>Applied: {applied.join(", ")}</p> : null}
							{stale.length ? (
								<p>Needs a new preview: {stale.join(", ")}</p>
							) : null}
							{conflicts.length ? (
								<p>Conflicts: {conflicts.join(", ")}</p>
							) : null}
							{undo ? (
								<div role="status">
									{undo.restored.length ? (
										<p>Restored: {undo.restored.join(", ")}</p>
									) : null}
									{undo.conflicts.length ? (
										<p>
											Not restored due to conflicts: {undo.conflicts.join(", ")}
										</p>
									) : null}
									{!undo.restored.length && !undo.conflicts.length ? (
										<p>No fields were restored.</p>
									) : null}
								</div>
							) : null}
							<div className="flex flex-wrap gap-2">
								{(status === "rejected" ||
									status === "rolled_back" ||
									stale.length > 0 ||
									conflicts.length > 0) &&
								status !== "recovery_pending" ? (
									<Button
										type="button"
										size="sm"
										variant="outline"
										disabled={disabled}
										onClick={() => onRetry(result)}
									>
										Preview again for {name}
									</Button>
								) : null}
								{status === "applied" && applied.length && !undo ? (
									<Button
										type="button"
										size="sm"
										variant="outline"
										disabled={disabled}
										onClick={() => onUndo(result)}
									>
										Undo for {name}
									</Button>
								) : null}
							</div>
						</li>
					);
				})}
			</ul>
		</section>
	);
}
