import { useState } from "react";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { RemoteConfigEditor } from "./RemoteConfigEditor";
export function RemoteConfigBrowser({
	environmentId,
	claude,
	codex,
}: {
	environmentId: string;
	claude: boolean;
	codex: boolean;
}) {
	const [agent, setAgent] = useState<"claude-code" | "codex" | null>(null);
	return (
		<div className="space-y-3">
			<ToggleGroup
				type="single"
				variant="outline"
				value={agent ?? ""}
				onValueChange={(value) => {
					if (value === "claude-code" || value === "codex") setAgent(value);
				}}
			>
				{claude && (
					<ToggleGroupItem value="claude-code">
						Open Claude Code configurations
					</ToggleGroupItem>
				)}
				{codex && (
					<ToggleGroupItem value="codex">
						Open Codex configurations
					</ToggleGroupItem>
				)}
			</ToggleGroup>
			{agent && (
				<RemoteConfigEditor
					key={`${environmentId}:${agent}`}
					environmentId={environmentId}
					agent={agent}
				/>
			)}
		</div>
	);
}
