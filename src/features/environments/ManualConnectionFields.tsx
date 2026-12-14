import { useTranslation } from "react-i18next";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

export function ManualConnectionFields({
	formId,
	host,
	user,
	port,
	disabled = false,
	onChanged,
	onHostChange,
	onUserChange,
	onPortChange,
}: {
	formId: string;
	host: string;
	user: string;
	port: string;
	disabled?: boolean;
	onChanged: () => void;
	onHostChange: (value: string) => void;
	onUserChange: (value: string) => void;
	onPortChange: (value: string) => void;
}) {
	const { t } = useTranslation();
	return (
		<div className="grid gap-2 sm:grid-cols-3">
			<div className="space-y-1.5">
				<Label htmlFor={`${formId}-host`}>{t("environments.host")}</Label>
				<Input
					id={`${formId}-host`}
					disabled={disabled}
					value={host}
					onChange={(event) => {
						onChanged();
						onHostChange(event.target.value);
					}}
				/>
			</div>
			<div className="space-y-1.5">
				<Label htmlFor={`${formId}-user`}>{t("environments.user")}</Label>
				<Input
					id={`${formId}-user`}
					disabled={disabled}
					value={user}
					onChange={(event) => {
						onChanged();
						onUserChange(event.target.value);
					}}
				/>
			</div>
			<div className="space-y-1.5">
				<Label htmlFor={`${formId}-port`}>{t("environments.port")}</Label>
				<Input
					id={`${formId}-port`}
					disabled={disabled}
					type="number"
					min="1"
					max="65535"
					value={port}
					onChange={(event) => {
						onChanged();
						onPortChange(event.target.value);
					}}
				/>
			</div>
		</div>
	);
}
