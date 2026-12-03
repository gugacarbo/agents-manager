import { useId, useState } from "react";
import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Toggle } from "@/components/ui/toggle";
export function SettingsForm({
	settings,
	onChange,
}: {
	settings: Record<string, string>;
	onChange: (settings: Record<string, string>) => void;
}) {
	const id = useId();
	const [key, setKey] = useState("");
	const [reveal, setReveal] = useState(false);
	return (
		<div className="space-y-3">
			<div className="flex items-center justify-between">
				<h3 className="font-medium">Settings</h3>
				<Toggle
					variant="outline"
					size="sm"
					pressed={reveal}
					onPressedChange={setReveal}
				>
					{reveal ? "Hide values" : "Reveal values"}
				</Toggle>
			</div>
			<FieldDescription className="text-xs">
				Values use JSON syntax. Existing keys and nested objects are preserved.
			</FieldDescription>
			{Object.entries(settings).map(([name, value]) => (
				<Field key={name} className="gap-1.5">
					<FieldLabel htmlFor={`${id}-setting-${name}`}>{name}</FieldLabel>
					<Input
						id={`${id}-setting-${name}`}
						className="font-mono"
						type={reveal ? "text" : "password"}
						value={value}
						onChange={(event) =>
							onChange({ ...settings, [name]: event.target.value })
						}
					/>
				</Field>
			))}
			<div className="flex items-end gap-2">
				<Field className="flex-1 gap-1.5">
					<FieldLabel htmlFor={`${id}-new-key`}>New setting key</FieldLabel>
					<Input
						id={`${id}-new-key`}
						value={key}
						onChange={(event) => setKey(event.target.value)}
					/>
				</Field>
				<Button
					variant="outline"
					disabled={!key.trim() || key in settings}
					onClick={() => {
						onChange({ ...settings, [key]: '""' });
						setKey("");
					}}
				>
					Add setting
				</Button>
			</div>
		</div>
	);
}
