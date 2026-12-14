import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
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
	disabled = false,
	onChange,
}: {
	id: string;
	value: string;
	disabled?: boolean;
	onChange: (value: string) => void;
}) {
	const { t } = useTranslation();
	const [aliases, setAliases] = useState<string[]>([]);
	const [warnings, setWarnings] = useState<string[]>([]);
	const [error, setError] = useState("");
	useEffect(() => {
		let live = true;
		environments
			.listAliases()
			.then((discovery) => {
				if (live) {
					setAliases(discovery.aliases);
					setWarnings(discovery.warnings);
				}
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
			<Label htmlFor={id}>{t("environments.sshalias")}</Label>
			<Combobox
				items={aliases}
				disabled={disabled}
				inputValue={value}
				onInputValueChange={onChange}
				onValueChange={(item) => {
					if (typeof item === "string") onChange(item);
				}}
			>
				<ComboboxInput id={id} disabled={disabled} />
				<ComboboxContent>
					<ComboboxEmpty>
						{t("environments.nomatchingaliasesyoucan")}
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
					{t("environments.couldnotloadsshaliases", { error })}
				</p>
			)}
			{!error && warnings.length > 0 && (
				<p role="status" className="text-sm text-muted-foreground">
					{t("environments.somesshaliasesmaybemissing", {
						warnings: warnings.join("; "),
					})}
				</p>
			)}
		</div>
	);
}
