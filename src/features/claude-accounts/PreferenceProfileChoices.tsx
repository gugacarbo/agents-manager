import {
	NativeSelect,
	NativeSelectOption,
} from "@/components/ui/native-select";
import type { DesktopQuotaProfile_Serialize } from "@/lib/claude-accounts";
import { PreferenceCheck } from "./DesktopPreferencePanels";

type Profile = DesktopQuotaProfile_Serialize;
export function PreferenceProfileChoices({
	profiles,
	eligible,
	selectedDestinations,
	referenceId,
	name,
	disabled,
	onReference,
	onDestinations,
	onDestination,
}: {
	profiles: Profile[];
	eligible: Profile[];
	selectedDestinations: string[];
	referenceId: string;
	name: (id: string) => string;
	disabled: boolean;
	onReference: (id: string) => void;
	onDestinations: (ids: string[]) => void;
	onDestination: (id: string, checked: boolean) => void;
}) {
	return (
		<>
			<label
				htmlFor="desktop-preference-reference"
				className="block space-y-1 font-medium"
			>
				<span>Reference profile</span>
				<NativeSelect
					id="desktop-preference-reference"
					value={referenceId}
					disabled={disabled}
					onChange={(event) => {
						onReference(event.target.value);
					}}
				>
					{profiles.map(({ id }) => (
						<NativeSelectOption key={id} value={id}>
							{name(id)}
						</NativeSelectOption>
					))}
				</NativeSelect>
			</label>
			<fieldset className="space-y-1">
				<legend className="font-medium">Destination profiles</legend>
				{eligible.length ? (
					<>
						<PreferenceCheck
							name="Select all destinations"
							checked={
								selectedDestinations.length === eligible.length
									? true
									: selectedDestinations.length
										? "indeterminate"
										: false
							}
							disabled={disabled}
							onChange={(checked) => {
								onDestinations(checked ? eligible.map(({ id }) => id) : []);
							}}
						/>
						{eligible.map(({ id }) => (
							<PreferenceCheck
								key={id}
								name={name(id)}
								checked={selectedDestinations.includes(id)}
								disabled={disabled}
								onChange={(checked) => onDestination(id, checked)}
							/>
						))}
					</>
				) : (
					<p className="text-muted-foreground">
						No other isolated profiles are available.
					</p>
				)}
			</fieldset>
		</>
	);
}
