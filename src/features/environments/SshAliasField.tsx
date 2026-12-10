import { useEffect, useState } from "react";
import {
	Combobox,
	ComboboxContent,
	ComboboxEmpty,
	ComboboxInput,
	ComboboxItem,
	ComboboxList,
} from "@/components/ui/combobox";
import { Label } from "@/components/ui/label";
import { environments } from "@/lib/ipc/environments";

export function SshAliasField({
	id,
	value,
	onChange,
}: {
	id: string;
	value: string;
	onChange: (value: string) => void;
}) {
	const [aliases, setAliases] = useState<string[]>([]);
	const [error, setError] = useState("");
	useEffect(() => {
		let live = true;
		environments
			.listAliases()
			.then((items) => {
				if (live) setAliases(items);
			})
			.catch((err) => {
				if (live) setError(environments.message(err));
			});
		return () => {
			live = false;
		};
	}, []);
	return (
		<div className="space-y-1.5">
			<Label htmlFor={id}>SSH alias</Label>
			<Combobox
				items={aliases}
				inputValue={value}
				onInputValueChange={onChange}
				onValueChange={(item) => {
					if (typeof item === "string") onChange(item);
				}}
			>
				<ComboboxInput id={id} />
				<ComboboxContent>
					<ComboboxEmpty>
						No matching aliases. You can enter one manually.
					</ComboboxEmpty>
					<ComboboxList>
						{(item: string) => (
							<ComboboxItem key={item} value={item}>
								{item}
							</ComboboxItem>
						)}
					</ComboboxList>
				</ComboboxContent>
			</Combobox>
			{error && (
				<p role="status" className="text-sm text-muted-foreground">
					Could not load SSH aliases: {error}. Enter an alias manually.
				</p>
			)}
		</div>
	);
}
