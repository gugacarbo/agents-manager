import type { Server } from "@/lib/utils/structured";
import { McpDestinationSection } from "./McpDestinationSection";
import { McpGlobalSection } from "./McpGlobalSection";
import type { McpCatalogEntry, McpDestination } from "./mcp-data";

interface McpDetailProps {
	scope: "global" | "agent";
	entry: McpCatalogEntry | null;
	names: string[];
	destinations: McpDestination[];
	selectedDestinationId: string;
	pending: boolean;
	onSelectDestination: (destinationId: string) => void;
	onSaveGlobal: (input: {
		server: Server;
		enabledIn: Record<string, boolean>;
		originalName?: string;
	}) => Promise<boolean>;
	onRemoveGlobal: (name: string) => Promise<boolean>;
	onSaveDestination: (input: {
		destinationId: string;
		label: string;
		server: Server;
		originalName?: string;
	}) => Promise<boolean>;
	onRemoveDestination: (
		destinationId: string,
		name: string,
		keep?: boolean,
	) => Promise<boolean>;
	onSavedName: (name: string) => void;
	onDirtyChange: (dirty: boolean) => void;
}

export function McpDetail({
	scope,
	entry,
	names,
	destinations,
	selectedDestinationId,
	pending,
	onSelectDestination,
	onSaveGlobal,
	onRemoveGlobal,
	onSaveDestination,
	onRemoveDestination,
	onSavedName,
	onDirtyChange,
}: McpDetailProps) {
	const baseServer = entry?.locations[0]?.server ?? entry?.library?.server;
	const selectedName = entry?.name ?? null;
	const activeDestination =
		scope === "agent"
			? (destinations.find(
					(destination) => destination.id === selectedDestinationId,
				) ??
				destinations.find((destination) =>
					destination.servers.some((server) => server.name === selectedName),
				) ??
				destinations[0])
			: undefined;
	const destinationKey = `${selectedName ?? "new"}:${activeDestination?.id}`;

	return (
		<>
			{scope === "global" ? (
				<McpGlobalSection
					key={selectedName ?? "new"}
					server={baseServer}
					names={names}
					destinations={destinations}
					pending={pending}
					onSave={onSaveGlobal}
					onRemove={onRemoveGlobal}
					onSavedName={onSavedName}
					onDirtyChange={onDirtyChange}
				/>
			) : activeDestination ? (
				<McpDestinationSection
					key={destinationKey}
					destination={activeDestination}
					destinations={destinations}
					selectedName={selectedName}
					baseServer={baseServer}
					pending={pending}
					onSelectDestination={onSelectDestination}
					onSave={onSaveDestination}
					onRemove={onRemoveDestination}
					onSavedName={onSavedName}
					onDirtyChange={onDirtyChange}
				/>
			) : null}
		</>
	);
}
