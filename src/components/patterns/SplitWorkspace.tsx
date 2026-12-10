import type { ReactNode } from "react";
import {
	ResizableHandle,
	ResizablePanel,
	ResizablePanelGroup,
} from "@/components/ui/resizable";
import { cn } from "@/lib/utils/utils";

export interface SplitWorkspaceProps {
	primary: ReactNode;
	secondary: ReactNode;
	defaultPrimarySize?: number;
	minPrimarySize?: number;
	maxPrimarySize?: number;
	className?: string;
}

export function SplitWorkspace({
	primary,
	secondary,
	defaultPrimarySize = 34,
	minPrimarySize = 22,
	maxPrimarySize = 55,
	className,
}: SplitWorkspaceProps) {
	const defaultSecondarySize = Math.max(0, 100 - defaultPrimarySize);

	return (
		<div
			className={cn(
				"overflow-hidden rounded-xl border border-border bg-card",
				className,
			)}
		>
			<ResizablePanelGroup orientation="horizontal">
				<ResizablePanel
					defaultSize={`${defaultPrimarySize}%`}
					minSize={`${minPrimarySize}%`}
					maxSize={`${maxPrimarySize}%`}
				>
					{primary}
				</ResizablePanel>
				<ResizableHandle />
				<ResizablePanel defaultSize={`${defaultSecondarySize}%`}>
					{secondary}
				</ResizablePanel>
			</ResizablePanelGroup>
		</div>
	);
}
