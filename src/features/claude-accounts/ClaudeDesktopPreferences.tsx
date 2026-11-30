import { Button } from "@/components/ui/button";
import type { DesktopQuotaProfile_Serialize } from "@/lib/claude-accounts";
import {
	PreferenceConfirmation,
	PreferencePreview,
} from "./DesktopPreferencePanels";
import { PreferenceResults } from "./DesktopPreferenceResults";
import { PreferenceProfileChoices } from "./PreferenceProfileChoices";

import { useDesktopPreferences } from "./useDesktopPreferences";

export function ClaudeDesktopPreferences({
	profiles,
	switching,
}: {
	profiles: DesktopQuotaProfile_Serialize[];
	switching: boolean;
}) {
	const {
		referenceId,
		eligible,
		selectedDestinations,
		entries,
		itemCount,
		disabled,
		currentReview,
		name,
		clearReview,
		preview,
		updateException,
		apply,
		retry,
		undo,
		selectDestination,
		setReference,
		setDestinations,
		busy,
		failure,
		selection,
		setSelection,
		setConfirming,
		confirming,
		results,
	} = useDesktopPreferences({ profiles, switching });
	if (!profiles.length) return null;

	return (
		<section
			aria-label="Apply Claude Desktop settings"
			className="space-y-3 rounded-lg border border-border p-4 text-sm"
		>
			<h3 className="font-medium">Apply Claude Desktop settings</h3>
			<p className="text-muted-foreground">
				Copy selected interface preferences and MCP servers from a reference
				profile. This does not copy sign-ins or conversations.
			</p>
			<PreferenceProfileChoices
				profiles={profiles}
				eligible={eligible}
				selectedDestinations={selectedDestinations}
				referenceId={referenceId}
				name={name}
				disabled={disabled}
				onReference={(id) => {
					setReference(id);
					setDestinations([]);
					clearReview();
				}}
				onDestination={selectDestination}
				onDestinations={(ids) => {
					clearReview();
					setDestinations(ids);
				}}
			/>
			<Button
				type="button"
				variant="outline"
				disabled={disabled || !selectedDestinations.length}
				onClick={() => preview(referenceId, selectedDestinations)}
			>
				Preview changes
			</Button>
			{busy ? <p role="status">{busy}…</p> : null}
			{failure ? (
				<p role="alert" className="text-destructive">
					{failure}
				</p>
			) : null}
			{currentReview ? (
				<>
					<PreferencePreview
						review={currentReview}
						selection={selection}
						disabled={disabled}
						profileName={name}
						onException={updateException}
						onSelect={(id, field, checked) =>
							setSelection((previous) => {
								const existing = previous[id] ?? [];
								return {
									...previous,
									[id]: checked
										? [...existing, field]
										: existing.filter((value) => value !== field),
								};
							})
						}
					/>
					<div className="flex flex-wrap gap-2">
						<Button
							type="button"
							disabled={disabled || !itemCount}
							onClick={() => setConfirming(true)}
						>
							Apply selected changes
						</Button>
						<Button
							type="button"
							variant="outline"
							disabled={disabled}
							onClick={clearReview}
						>
							Cancel preference review
						</Button>
					</div>
					{confirming && !switching ? (
						<PreferenceConfirmation
							count={itemCount}
							destinations={entries.length}
							onConfirm={apply}
							onCancel={() => setConfirming(false)}
						/>
					) : null}
				</>
			) : null}
			<PreferenceResults
				results={results}
				disabled={disabled}
				profileName={name}
				onRetry={retry}
				onUndo={undo}
			/>
		</section>
	);
}
