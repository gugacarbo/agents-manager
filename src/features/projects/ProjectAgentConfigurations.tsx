import { Link } from "@tanstack/react-router";
import { Asterisk, Orbit, SquareTerminal } from "lucide-react";
import { useTranslation } from "react-i18next";
import { buttonVariants } from "@/components/ui/button";

const agents = [
	["claude-code", "Claude Code", Asterisk],
	["codex", "Codex", SquareTerminal],
	["antigravity", "Antigravity", Orbit],
] as const;

export function ProjectAgentConfigurations({
	projectId,
}: {
	projectId: string;
}) {
	const { t } = useTranslation();
	return (
		<nav
			aria-label={t("projects.agentconfigurations")}
			className="space-y-3 border-t border-border pt-4"
		>
			<h3 className="text-sm font-semibold">
				{t("projects.agentconfigurations")}
			</h3>
			<div className="flex flex-wrap gap-2">
				{agents.map(([kind, name, Icon]) => (
					<Link
						key={kind}
						to="/projects/$projectId/agents/$agentKind"
						params={{ projectId, agentKind: kind }}
						className={buttonVariants({ variant: "outline", size: "sm" })}
					>
						<Icon aria-hidden="true" />
						{name}
					</Link>
				))}
			</div>
		</nav>
	);
}
