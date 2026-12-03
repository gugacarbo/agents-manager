import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ButtonGroup } from "@/components/ui/button-group";
import { Empty, EmptyDescription, EmptyHeader } from "@/components/ui/empty";
import type { LibraryItem, SyncSelection } from "@/lib/library";

const statuses = {
	"in-sync": "In sync",
	drifted: "Drifted",
	"not-linked": "Not linked",
	"broken-symlink": "Broken symlink",
};
export function LinkedTargets({
	item,
	onInspect,
	onUnlink,
}: {
	item: LibraryItem;
	onInspect: (selection: SyncSelection[]) => void;
	onUnlink: (path: string) => void;
}) {
	return (
		<div className="space-y-2">
			<h3 className="font-medium">Linked targets</h3>
			{item.targets.length === 0 ? (
				<Empty className="items-start border-none p-0 text-left md:p-0">
					<EmptyHeader className="items-start text-left">
						<EmptyDescription>Not linked to any targets.</EmptyDescription>
					</EmptyHeader>
				</Empty>
			) : (
				<ul className="divide-y divide-border">
					{item.targets.map((target) => (
						<li
							key={target.path}
							className="flex flex-wrap items-center justify-between gap-2 py-2"
						>
							<div className="flex flex-wrap items-center gap-2 text-sm">
								<span>{target.path}</span>
								<Badge
									variant={target.status === "in-sync" ? "success" : "muted"}
								>
									{statuses[target.status]}
								</Badge>
							</div>
							<ButtonGroup>
								{(target.status === "drifted" ||
									target.status === "broken-symlink") && (
									<Button
										variant="outline"
										size="sm"
										onClick={() => {
											onInspect([
												{
													agent: target.agent,
													scope: target.scope,
													projectId: target.projectId,
												},
											]);
										}}
									>
										Inspect / repair
									</Button>
								)}
								<Button
									variant="outline"
									size="sm"
									onClick={() => onUnlink(target.path)}
								>
									Unlink
								</Button>
							</ButtonGroup>
						</li>
					))}
				</ul>
			)}
		</div>
	);
}
