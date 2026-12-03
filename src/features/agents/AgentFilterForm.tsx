import { Search } from "lucide-react";
import type { Ref } from "react";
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
	status: "all" | "detected" | "missing";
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
	return (
		<search aria-label="Filter agents">
			<ActionToolbar
				start={
					<InputGroup className="h-10 w-full min-w-0 sm:flex-1">
						<InputGroupAddon>
							<Search aria-hidden="true" />
						</InputGroupAddon>
						<InputGroupInput
							ref={searchRef}
							aria-label="Search by agent or path"
							type="search"
							value={values.query}
							onChange={(event) =>
								onFilterChange({ ...values, query: event.target.value })
							}
							placeholder="Search by agent or path"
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
								status === "missing"
							) {
								onFilterChange({ ...values, status });
							}
						}}
					>
						<SelectTrigger
							aria-label="Filter by status"
							className="h-10 cursor-pointer"
						>
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							<SelectItem value="all">All statuses</SelectItem>
							<SelectItem value="detected">Detected</SelectItem>
							<SelectItem value="missing">Not detected</SelectItem>
						</SelectContent>
					</Select>
				}
			/>
		</search>
	);
}
