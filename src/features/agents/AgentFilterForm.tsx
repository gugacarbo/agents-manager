import { Search } from "lucide-react";
import type { Ref } from "react";
import { useTranslation } from "react-i18next";
import { ActionToolbar } from "@/components/patterns";
import {
	InputGroup,
	InputGroupAddon,
	InputGroupInput,
} from "@/components/ui/input-group";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";

export interface AgentFilterValues {
	query: string;
	status: "all" | "detected" | "missing" | "unavailable";
}

interface AgentFilterFormProps {
	values: AgentFilterValues;
	onFilterChange: (values: AgentFilterValues) => void;
	searchRef: Ref<HTMLInputElement>;
}

export function AgentFilterForm({
	values,
	onFilterChange,
	searchRef,
}: AgentFilterFormProps) {
	const { t } = useTranslation();
	return (
		<search aria-label={t("agents.filteragents")}>
			<ActionToolbar
				start={
					<InputGroup className="h-10 w-full min-w-0 sm:flex-1">
						<InputGroupAddon>
							<Search aria-hidden="true" />
						</InputGroupAddon>
						<InputGroupInput
							ref={searchRef}
							aria-label={t("agents.searchbyagentorpath")}
							type="search"
							value={values.query}
							onChange={(event) =>
								onFilterChange({ ...values, query: event.target.value })
							}
							placeholder={t("agents.searchbyagentorpath")}
							className="h-10"
						/>
					</InputGroup>
				}
				end={
					<Select
						value={values.status}
						onValueChange={(status) => {
							if (
								status === "all" ||
								status === "detected" ||
								status === "missing" ||
								status === "unavailable"
							) {
								onFilterChange({ ...values, status });
							}
						}}
					>
						<SelectTrigger
							aria-label={t("agents.filterbystatus")}
							className="h-10 cursor-pointer"
						>
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							<SelectItem value="all">{t("agents.allstatuses")}</SelectItem>
							<SelectItem value="detected">{t("agents.detected")}</SelectItem>
							<SelectItem value="missing">{t("agents.notdetected")}</SelectItem>
							<SelectItem value="unavailable">
								{t("agents.unavailable")}
							</SelectItem>
						</SelectContent>
					</Select>
				}
			/>
		</search>
	);
}
