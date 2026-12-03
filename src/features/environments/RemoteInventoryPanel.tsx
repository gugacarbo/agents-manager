import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { RemoteConfigBrowser } from "@/features/configs";
import type { SshEnvironment, SshInventory } from "@/lib/environments";

interface RemoteInventoryPanelProps {
	environmentId: string;
	selected: SshEnvironment | undefined;
	inventory: SshInventory | null;
	loading: boolean;
	error: string;
	formOpen: boolean;
	onRefresh: () => void;
}

export function RemoteInventoryPanel({
	environmentId,
	selected,
	inventory,
	loading,
	error,
	formOpen,
	onRefresh,
}: RemoteInventoryPanelProps) {
	return (
		<section
			aria-label="Remote agent inventory"
			className="space-y-4 rounded-lg border border-border bg-card p-4"
		>
			<div className="flex flex-wrap justify-between gap-2">
				<div>
					<h1 className="text-xl font-semibold">
						{selected?.name ?? "SSH environment"}
					</h1>
					<p className="text-sm text-muted-foreground">
						SSH · Agent detection checks executables in the non-interactive PATH
						and in ~/.local/bin. Agent sign-in is not checked.
					</p>
				</div>
				<Button
					variant="outline"
					disabled={loading || formOpen}
					onClick={onRefresh}
				>
					Refresh inventory
				</Button>
			</div>
			{loading && (
				<p role="status" className="flex items-center gap-2 text-sm">
					<Spinner aria-hidden="true" />
					Checking remote agent inventory…
				</p>
			)}
			{error && (
				<Alert variant="destructive">
					<AlertDescription>{error}</AlertDescription>
				</Alert>
			)}
			{inventory && (
				<>
					<p className="font-mono text-sm wrap-anywhere">
						{inventory.user}@{inventory.host}:{inventory.port}
					</p>
					<ul className="divide-y divide-border">
						{(
							[
								["Claude Code", inventory.claude],
								["Codex", inventory.codex],
							] as const
						).map(([name, found]) => (
							<li key={name} className="flex justify-between gap-2 py-2">
								<span>{name}</span>
								<Badge variant={found ? "success" : "muted"}>
									{found ? "Detected" : "Not detected"}
								</Badge>
							</li>
						))}
					</ul>
					<RemoteConfigBrowser
						key={environmentId}
						environmentId={environmentId}
						claude={inventory.claude}
						codex={inventory.codex}
					/>
				</>
			)}
		</section>
	);
}
