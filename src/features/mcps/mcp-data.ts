import { i18n } from "@/lib/i18n";
import { isTauriRuntime, listAgents } from "@/lib/ipc/agents";
import type { ConfigEntry } from "@/lib/ipc/configs";
import { configs } from "@/lib/ipc/configs";
import { type Project, projects } from "@/lib/ipc/projects";
import type { AgentSummary } from "@/lib/ipc/schemas";
import { parseStructured, type Server } from "@/lib/utils/structured";
import { applyDenied, type McpDenyFile, parseDenyFile } from "./mcp-deny";
import type { McpLibraryServer } from "./mcp-library";
import { buildPreviewSnapshot, isDevPreviewEnabled } from "./mcp-preview";

type McpAgentKind = AgentSummary["kind"];
type McpScope = "global" | "project";
export type McpFormat = "json" | "toml";

export interface McpDestination {
	id: string;
	agent: McpAgentKind;
	agentName: string;
	scope: McpScope;
	projectId?: string;
	projectName?: string;
	path: string;
	format: McpFormat;
	exists: boolean;
	content: string;
	sha256: string;
	servers: Server[];
	unsupported: string[];
	error: string;
	/** Claude Code only: settings file whose deny list turns servers off. */
	denyFile?: McpDenyFile;
	/** Project `settings.json`, shared through Git, which can deny servers too. */
	sharedDenyFile?: McpDenyFile;
}

interface McpLocation {
	destination: McpDestination;
	server: Server;
}

export interface McpCatalogEntry {
	name: string;
	locations: McpLocation[];
	transports: Array<Server["transport"]>;
	detail: string;
	/** Set when the app's library also keeps this server. */
	library?: McpLibraryServer;
}

export interface McpSnapshot {
	agents: AgentSummary[];
	projects: Project[];
	destinations: McpDestination[];
	preview: boolean;
}

interface DestinationPlan {
	agent: AgentSummary;
	scope: McpScope;
	project?: Project;
}

export const mcpsQueryKey = ["mcps", "snapshot"] as const;

function emptySnapshot(): McpSnapshot {
	return { agents: [], projects: [], destinations: [], preview: false };
}

function destinationId(plan: DestinationPlan): string {
	return `${plan.agent.kind}:${plan.scope}:${plan.project?.id ?? "global"}`;
}

function chooseEntry(entries: ConfigEntry[]): ConfigEntry | undefined {
	return [...entries].sort((a, b) => entryScore(a) - entryScore(b))[0];
}

function entryScore(entry: ConfigEntry): number {
	let score = entry.exists ? 0 : 10;
	// Claude Code lists both the canonical home file and a legacy nested
	// copy; prefer the home `.claude.json` when both exist.
	if (entry.path.includes("/.claude/")) {
		score += 2;
	}
	return score;
}

/**
 * An unreadable or malformed deny file leaves the enabled state of every
 * server unknown. It must surface as an error, not as "no servers denied".
 */
async function readDenyFile(
	entry: ConfigEntry | undefined,
): Promise<{ file?: McpDenyFile; error?: string }> {
	if (!entry) return {};
	try {
		const doc = await configs.read(entry.path, entry);
		const file = parseDenyFile(entry.path, doc.content, doc.sha256);
		if (!file) {
			return {
				error: i18n.t("mcps.denyfileinvalid", { path: entry.path }),
			};
		}
		return { file };
	} catch (err) {
		return { error: configs.message(err) };
	}
}

async function readDestination(
	plan: DestinationPlan,
	entry: ConfigEntry,
	denyEntry?: ConfigEntry,
	sharedDenyEntry?: ConfigEntry,
): Promise<McpDestination> {
	const base: McpDestination = {
		id: destinationId(plan),
		agent: plan.agent.kind,
		agentName: plan.agent.name,
		scope: plan.scope,
		projectId: plan.project?.id,
		projectName: plan.project?.name,
		path: entry.path,
		format: entry.format === "toml" ? "toml" : "json",
		exists: entry.exists,
		content: "",
		sha256: "",
		servers: [],
		unsupported: [],
		error: "",
	};
	let denyError = "";
	if (plan.agent.kind === "claude-code") {
		const [deny, shared] = await Promise.all([
			readDenyFile(denyEntry),
			readDenyFile(sharedDenyEntry),
		]);
		base.denyFile = deny.file;
		base.sharedDenyFile = shared.file;
		denyError = deny.error ?? shared.error ?? "";
	}
	try {
		const doc = await configs.read(entry.path, entry);
		if (denyError) {
			return {
				...base,
				content: doc.content,
				sha256: doc.sha256,
				error: i18n.t("mcps.readerror", { message: denyError }),
			};
		}
		if (doc.content.trim() === "") {
			return { ...base, content: doc.content, sha256: doc.sha256 };
		}
		const parsed = parseStructured(doc.content, base.format, base.agent);
		return {
			...base,
			content: doc.content,
			sha256: doc.sha256,
			servers:
				base.agent === "claude-code"
					? applyDenied(parsed.servers, base.denyFile, base.sharedDenyFile)
					: parsed.servers,
			unsupported: parsed.unsupported,
		};
	} catch (err) {
		return {
			...base,
			error: configs.message(err),
		};
	}
}

export async function loadMcpSnapshot(): Promise<McpSnapshot> {
	if (!isTauriRuntime()) {
		return isDevPreviewEnabled() ? buildPreviewSnapshot() : emptySnapshot();
	}
	const [agentList, projectList] = await Promise.all([
		listAgents(),
		projects.list(),
	]);
	const installed = agentList.filter(
		(agent) => agent.detection.status === "detected",
	);
	const availableProjects = projectList.filter((project) => project.available);
	const plans: DestinationPlan[] = [];
	for (const agent of installed) {
		plans.push({ agent, scope: "global" });
	}
	for (const project of availableProjects) {
		for (const agent of installed) {
			plans.push({ agent, scope: "project", project });
		}
	}
	const listed = await Promise.all(
		plans.map(async (plan) => ({
			plan,
			entries: await configs.listForScope(plan.project?.id, plan.agent.kind),
		})),
	);
	const destinations = await Promise.all(
		listed.map(async ({ plan, entries }) => {
			const candidates = entries.filter(
				(entry) => entry.category === "mcps" && entry.format !== "markdown",
			);
			const entry = chooseEntry(candidates);
			const settingsNamed = (name: string) =>
				entries.find(
					(item) =>
						item.category === "settings" && item.path.endsWith(`/${name}`),
				);
			return entry
				? readDestination(
						plan,
						entry,
						...(plan.scope === "project"
							? [
									settingsNamed("settings.local.json"),
									settingsNamed("settings.json"),
								]
							: [settingsNamed("settings.json")]),
					)
				: null;
		}),
	);
	return {
		agents: agentList,
		projects: projectList,
		destinations: destinations.filter(
			(item): item is McpDestination => item !== null,
		),
		preview: false,
	};
}

function serverDetail(server: Server): string {
	if (server.transport === "http") {
		return server.url ?? "";
	}
	return [server.command ?? "", ...(server.args ?? [])]
		.filter((part) => part.length > 0)
		.join(" ");
}

export function buildCatalog(
	destinations: McpDestination[],
	library: McpLibraryServer[] = [],
): McpCatalogEntry[] {
	const grouped = new Map<string, McpLocation[]>();
	for (const { server } of library) grouped.set(server.name, []);
	for (const destination of destinations) {
		for (const server of destination.servers) {
			const locations = grouped.get(server.name) ?? [];
			locations.push({ destination, server });
			grouped.set(server.name, locations);
		}
	}
	return [...grouped.entries()]
		.map(([name, locations]) => {
			const kept = library.find((item) => item.server.name === name);
			const server = locations[0]?.server ?? kept?.server;
			return {
				name,
				locations,
				transports: [
					...new Set(
						[...locations, ...(kept ? [kept] : [])].map(
							(item) => item.server.transport,
						),
					),
				],
				detail: server ? serverDetail(server) : "",
				library: kept,
			};
		})
		.sort((a, b) => {
			const left = a.name.toLowerCase();
			const right = b.name.toLowerCase();
			if (left < right) return -1;
			if (left > right) return 1;
			return 0;
		});
}

export function filterCatalog(
	entries: McpCatalogEntry[],
	query: string,
): McpCatalogEntry[] {
	const needle = query.trim().toLowerCase();
	if (!needle) return entries;
	return entries.filter((entry) => {
		const haystack = [
			entry.name,
			entry.detail,
			...entry.transports,
			...entry.locations.flatMap(({ destination }) => [
				destination.agentName,
				destination.projectName ?? "",
				destination.path,
				destination.scope,
			]),
		]
			.join(" ")
			.toLowerCase();
		return haystack.includes(needle);
	});
}
