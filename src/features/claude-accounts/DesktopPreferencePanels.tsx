import { useId } from "react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import type { DesktopPreferencePreview } from "@/lib/claude-accounts";

type Selection = Record<string, string[]>;
export function PreferenceCheck({
	name,
	checked,
	disabled,
	onChange,
}: {
	name: string;
	checked: boolean | "indeterminate";
	disabled?: boolean;
	onChange: (checked: boolean) => void;
}) {
	const id = useId();
	return (
		<label htmlFor={id} className="flex items-center gap-2">
			<Checkbox
				id={id}
				aria-label={name}
				checked={checked}
				disabled={disabled}
				onCheckedChange={(value) => onChange(value === true)}
			/>
			{name}
		</label>
	);
}

export function PreferencePreview({
	review,
	selection,
	disabled,
	profileName,
	onSelect,
	onException,
}: {
	review: DesktopPreferencePreview;
	selection: Selection;
	disabled: boolean;
	profileName: (id: string) => string;
	onSelect: (destinationId: string, fieldId: string, checked: boolean) => void;
	onException: (
		destinationId: string,
		fieldId: string,
		enabled: boolean,
	) => void;
}) {
	return (
		<section aria-label="Preferences preview" className="space-y-3">
			<p className="text-muted-foreground">
				Select the changes to apply. Preview values are safe summaries;
				exceptions keep local settings and are saved separately.
			</p>
			{review.destinations.map(({ destinationId, items, reason }) => (
				<fieldset
					aria-label={profileName(destinationId)}
					key={destinationId}
					className="space-y-2 rounded-md border border-border p-3"
				>
					<legend className="px-1 font-medium">
						{profileName(destinationId)}
					</legend>
					{reason ? <p>{reason}</p> : null}
					{!items.length && !reason ? <p>No settings to review.</p> : null}
					<ul className="divide-y divide-border">
						{items.map((item) => (
							<li key={item.fieldId} className="space-y-1 py-2 break-words">
								<PreferenceCheck
									name={item.fieldId}
									checked={
										selection[destinationId]?.includes(item.fieldId) ?? false
									}
									disabled={
										disabled ||
										!!reason ||
										item.exception ||
										item.availability !== "available"
									}
									onChange={(checked) =>
										onSelect(destinationId, item.fieldId, checked)
									}
								/>
								<p>Current: {item.current}</p>
								<p>Proposed: {item.proposed}</p>
								{item.availability !== "available" ? (
									<p>
										{item.availability === "blocked"
											? "Unavailable"
											: "Unchanged"}
										{item.reason ? `: ${item.reason}` : ""}
									</p>
								) : item.reason ? (
									<p>{item.reason}</p>
								) : null}
								{item.exception ? <p>Exception: keep local setting.</p> : null}
								{item.exception || item.availability === "available" ? (
									<Button
										type="button"
										size="sm"
										variant="outline"
										disabled={disabled}
										onClick={() =>
											onException(destinationId, item.fieldId, !item.exception)
										}
									>
										{item.exception ? "Remove" : "Save"} exception for{" "}
										{item.fieldId}
									</Button>
								) : null}
							</li>
						))}
					</ul>
				</fieldset>
			))}
		</section>
	);
}

export function PreferenceConfirmation({
	count,
	destinations,
	onConfirm,
	onCancel,
}: {
	count: number;
	destinations: number;
	onConfirm: () => void;
	onCancel: () => void;
}) {
	return (
		<div
			role="dialog"
			aria-label="Confirm preference changes"
			className="space-y-2 rounded-md border border-border bg-muted p-3"
		>
			<p>
				Close Claude Desktop completely before applying {count} selected item(s)
				to {destinations} destination(s).
			</p>
			<div className="flex flex-wrap gap-2">
				<Button type="button" onClick={onConfirm}>
					Confirm Desktop is closed and apply
				</Button>
				<Button type="button" variant="outline" onClick={onCancel}>
					Back to preview
				</Button>
			</div>
		</div>
	);
}
