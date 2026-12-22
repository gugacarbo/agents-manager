import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import {
	configs,
	isExternalConflict,
	structuredConfigs,
} from "@/lib/ipc/configs";
import { errorCode } from "@/lib/ipc/ipc-errors";
import { library, libraryItemsQueryKey } from "@/lib/ipc/library";
import type { Server } from "@/lib/utils/structured";
import {
	loadMcpSnapshot,
	type McpDestination,
	type McpSnapshot,
	mcpsQueryKey,
} from "./mcp-data";
import { denyKey, nextDenied } from "./mcp-deny";
import {
	loadMcpLibrary,
	mcpLibraryQueryKey,
	rawServer,
	saveToLibrary,
} from "./mcp-library";
import {
	changesFile,
	destinationLabel,
	isDestinationEditable,
	removeServer,
	sameDefinition,
	upsertServer,
	writeStatus,
} from "./mcp-validation";

interface SaveRequest {
	destination: McpDestination;
	servers: Server[];
}

function sameServers(before: Server[], after: Server[]): boolean {
	return (
		before.length === after.length &&
		before.every((server, index) => {
			const other = after[index];
			return other !== undefined && sameDefinition(server, other);
		})
	);
}

async function saveDestinationFiles({ destination, servers }: SaveRequest) {
	const { denyFile } = destination;
	if (denyFile) {
		const denied = nextDenied(denyFile, destination.servers, servers);
		if (denied) {
			await structuredConfigs.save(
				{
					path: denyFile.path,
					expectedSha256: denyFile.sha256,
					...(denied.length > 0
						? { settingsPatch: { [denyKey]: denied } }
						: { settingsRemove: [denyKey] }),
				},
				denyFile.content,
			);
		}
		// Clearing a deny entry is enough to enable; leave the MCP file alone.
		if (sameServers(destination.servers, servers)) return;
	}
	await structuredConfigs.save(
		{
			path: destination.path,
			expectedSha256: destination.sha256,
			mcpServers: servers,
		},
		destination.content,
	);
}

export function useMcps() {
	const { t } = useTranslation();
	const queryClient = useQueryClient();
	const [actionError, setActionError] = useState("");
	const [conflict, setConflict] = useState(false);
	const [pending, setPending] = useState(false);

	const query = useQuery({
		queryKey: mcpsQueryKey,
		queryFn: loadMcpSnapshot,
		staleTime: 30_000,
	});
	const snapshot: McpSnapshot | null = query.data ?? null;
	// Separate query: an SSH library may be slow or offline.
	const libraryQuery = useQuery({
		queryKey: mcpLibraryQueryKey,
		queryFn: loadMcpLibrary,
		staleTime: 30_000,
	});

	const refresh = useCallback(async () => {
		await Promise.all([
			queryClient.invalidateQueries({ queryKey: mcpsQueryKey }),
			queryClient.invalidateQueries({ queryKey: mcpLibraryQueryKey }),
		]);
		void queryClient.invalidateQueries({ queryKey: libraryItemsQueryKey });
		void queryClient.invalidateQueries({ queryKey: ["configs"] });
	}, [queryClient]);

	const retry = useCallback(() => {
		void query.refetch();
	}, [query]);

	function fail(message: string) {
		setActionError(message);
		toast.error(message);
	}

	function blockedMessage(destination: McpDestination): string | null {
		if (destination.error) {
			return t("mcps.readerror", { message: destination.error });
		}
		if (destination.unsupported.length > 0) {
			return t("mcps.blockeddestination", {
				path: destination.path,
				items: destination.unsupported.join(", "),
			});
		}
		return null;
	}

	async function saveFiles(requests: SaveRequest[]) {
		const saved: string[] = [];
		for (const request of requests) {
			const { destination } = request;
			try {
				await saveDestinationFiles(request);
			} catch (err) {
				if (saved.length === 0 || isExternalConflict(err)) throw err;
				throw new Error(
					t("mcps.savedpartial", {
						saved: saved.join(", "),
						failed: destinationLabel(destination, t),
						message: configs.message(err),
					}),
				);
			}
			saved.push(destinationLabel(destination, t));
		}
	}

	/** Keeps the definition in the app before the last agent file drops it. */
	async function keepInLibrary(
		server: Server,
		originalName: string | undefined,
		source: McpDestination | undefined,
	) {
		const { data } = await libraryQuery.refetch({ throwOnError: true });
		const kept = data?.find(
			(item) => item.server.name === (originalName ?? server.name),
		);
		try {
			await saveToLibrary(
				server,
				source ? rawServer(source, originalName) : (kept?.raw ?? {}),
				kept?.itemId,
			);
		} catch (err) {
			if (errorCode(err) !== "SecretConfirmationRequired") throw err;
			throw new Error(t("mcps.libraryremotesecrets"));
		}
	}

	async function runSave(
		requests: SaveRequest[],
		successMessage: string,
		hooks: {
			before?: () => Promise<unknown>;
			after?: () => Promise<unknown>;
		} = {},
	) {
		setPending(true);
		setActionError("");
		setConflict(false);
		try {
			await hooks.before?.();
			await saveFiles(requests);
			await hooks.after?.();
			toast.success(successMessage);
			await refresh();
			return true;
		} catch (err) {
			const isConflict = isExternalConflict(err);
			if (isConflict) {
				setConflict(true);
			}
			fail(isConflict ? t("mcps.conflict") : configs.message(err));
			void refresh();
			return false;
		} finally {
			setPending(false);
		}
	}

	async function saveGlobal(input: {
		server: Server;
		enabledIn: Record<string, boolean>;
		originalName?: string;
	}): Promise<boolean> {
		if (!snapshot) return false;
		const targets = snapshot.destinations.filter(
			(destination) => destination.scope === "global",
		);
		if (targets.length === 0) {
			fail(t("mcps.errornosagents"));
			return false;
		}
		const blocked = targets.filter(
			(destination) => !isDestinationEditable(destination),
		);
		if (blocked.length > 0) {
			fail(
				t("mcps.errorblocked", {
					items: blocked.map((destination) => destination.path).join(", "),
				}),
			);
			return false;
		}
		const requests = targets.flatMap((destination) => {
			const server = {
				...input.server,
				enabled: input.enabledIn[destination.id] ?? false,
			};
			const status = writeStatus(destination, server, input.originalName);
			if (!changesFile(status)) return [];
			return {
				destination,
				servers:
					status === "remove" && input.originalName
						? removeServer(destination.servers, input.originalName)
						: upsertServer(destination.servers, input.originalName, server),
			};
		});
		const holder = targets.find((destination) =>
			destination.servers.some((item) => item.name === input.originalName),
		);
		if (!targets.some(({ id }) => input.enabledIn[id])) {
			const stays = targets.some((destination) =>
				destination.servers.some(
					(item) => item.name === input.originalName && !item.enabled,
				),
			);
			// Off everywhere: the app keeps what no agent file will have.
			if (!stays) {
				return runSave(requests, t("mcps.keptinlibrary"), {
					before: () => keepInLibrary(input.server, input.originalName, holder),
				});
			}
		}
		return runSave(
			requests,
			requests.length === targets.length
				? t("mcps.savedall")
				: t("mcps.saveddestination", {
						destination: requests
							.map(({ destination }) => destination.agentName)
							.join(", "),
					}),
		);
	}

	async function saveDestination(input: {
		destinationId: string;
		label: string;
		server: Server;
		originalName?: string;
	}): Promise<boolean> {
		const destination = snapshot?.destinations.find(
			(item) => item.id === input.destinationId,
		);
		if (!destination) return false;
		const blocked = blockedMessage(destination);
		if (blocked) {
			fail(blocked);
			return false;
		}
		return runSave(
			[
				{
					destination,
					servers: upsertServer(
						destination.servers,
						input.originalName,
						input.server,
					),
				},
			],
			t("mcps.saveddestination", { destination: input.label }),
		);
	}

	async function removeGlobal(name: string): Promise<boolean> {
		if (!snapshot) return false;
		const targets = snapshot.destinations.filter(
			(destination) =>
				destination.scope === "global" &&
				destination.servers.some((server) => server.name === name),
		);
		const kept = libraryQuery.data?.find((item) => item.server.name === name);
		if (targets.length === 0 && !kept) return false;
		const blocked = targets.filter(
			(destination) => !isDestinationEditable(destination),
		);
		if (blocked.length > 0) {
			fail(
				t("mcps.errorblocked", {
					items: blocked.map((destination) => destination.path).join(", "),
				}),
			);
			return false;
		}
		return runSave(
			targets.map((destination) => ({
				destination,
				servers: removeServer(destination.servers, name),
			})),
			t("mcps.removed"),
			{ after: async () => kept && library.delete(kept.itemId) },
		);
	}

	/** `keep`: switched off, so the last definition goes to the library. */
	async function removeFromDestination(
		destinationId: string,
		name: string,
		keep = false,
	): Promise<boolean> {
		const destination = snapshot?.destinations.find(
			(item) => item.id === destinationId,
		);
		if (!destination) return false;
		const blocked = blockedMessage(destination);
		if (blocked) {
			fail(blocked);
			return false;
		}
		const server = destination.servers.find((item) => item.name === name);
		const keepsLast =
			keep &&
			!snapshot?.destinations.some(
				(item) =>
					item.id !== destinationId &&
					item.scope === "global" &&
					item.servers.some((other) => other.name === name),
			);
		return runSave(
			[
				{
					destination,
					servers: removeServer(destination.servers, name),
				},
			],
			keepsLast ? t("mcps.keptinlibrary") : t("mcps.removed"),
			{
				before: async () =>
					keepsLast && server && keepInLibrary(server, name, destination),
			},
		);
	}

	async function reload() {
		setActionError("");
		setConflict(false);
		await refresh();
	}

	return {
		snapshot,
		library: libraryQuery.data ?? [],
		loading: query.isPending,
		error: query.isError ? configs.message(query.error) : "",
		actionError,
		conflict,
		pending,
		saveGlobal,
		saveDestination,
		removeGlobal,
		removeFromDestination,
		reload,
		retry,
	};
}
