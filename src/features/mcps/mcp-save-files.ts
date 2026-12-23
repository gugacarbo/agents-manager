import type { TFunction } from "i18next";
import {
	configs,
	isExternalConflict,
	structuredConfigs,
} from "@/lib/ipc/configs";
import type { Server } from "@/lib/utils/structured";
import type { McpDestination } from "./mcp-data";
import {
	denyKey,
	type McpDenyFile,
	nextDenied,
	releasedDenied,
} from "./mcp-deny";
import { destinationLabel, sameDefinition } from "./mcp-validation";

export interface SaveRequest {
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

/** Some files were already written when `cause` happened. */
export class PartialSaveError extends Error {
	constructor(
		readonly written: string[],
		override readonly cause: unknown,
		message = "",
	) {
		super(message);
	}
}

function writeDenied(file: McpDenyFile, denied: unknown[]) {
	return structuredConfigs.save(
		{
			path: file.path,
			expectedSha256: file.sha256,
			...(denied.length > 0
				? { settingsPatch: { [denyKey]: denied } }
				: { settingsRemove: [denyKey] }),
		},
		file.content,
	);
}

/**
 * The deny list first gains the new names and only loses the old ones after the
 * MCP file is written, so a failure halfway never switches a server back on.
 */
export async function saveDestinationFiles({
	destination,
	servers,
}: SaveRequest) {
	const { denyFile, sharedDenyFile } = destination;
	const denied = denyFile
		? nextDenied(denyFile, destination.servers, servers, sharedDenyFile)
		: null;
	const released = sharedDenyFile
		? releasedDenied(sharedDenyFile, servers)
		: null;
	// Clearing a deny entry is enough to enable; leave the MCP file alone.
	if (denyFile && sameServers(destination.servers, servers)) {
		if (denied) await writeDenied(denyFile, denied);
		if (sharedDenyFile && released) {
			try {
				await writeDenied(sharedDenyFile, released);
			} catch (err) {
				if (!denied) throw err;
				throw new PartialSaveError([denyFile.path], err);
			}
		}
		return;
	}
	const added =
		denied?.filter((item) => !denyFile?.denied.includes(item)) ?? [];
	const interim =
		denyFile && added.length > 0 ? [...denyFile.denied, ...added] : null;
	const written: string[] = [];
	try {
		if (denyFile && interim) {
			await writeDenied(denyFile, interim);
			written.push(denyFile.path);
		}
		await structuredConfigs.save(
			{
				path: destination.path,
				expectedSha256: destination.sha256,
				mcpServers: servers,
			},
			destination.content,
		);
		written.push(destination.path);
		if (
			denyFile &&
			denied &&
			denied.length !== (interim ?? denyFile.denied).length
		) {
			const current = interim
				? { ...denyFile, ...(await configs.read(denyFile.path)) }
				: denyFile;
			await writeDenied(current, denied);
			written.push(denyFile.path);
		}
		if (sharedDenyFile && released) {
			await writeDenied(sharedDenyFile, released);
		}
	} catch (err) {
		if (written.length === 0) throw err;
		throw new PartialSaveError(written, err);
	}
}

/** Writes each destination, naming what was already written on failure. */
export async function saveFiles(requests: SaveRequest[], t: TFunction) {
	const saved: string[] = [];
	for (const request of requests) {
		const { destination } = request;
		try {
			await saveDestinationFiles(request);
		} catch (err) {
			const partial = err instanceof PartialSaveError;
			const cause = partial ? err.cause : err;
			const written = [...saved, ...new Set(partial ? err.written : [])];
			if (written.length === 0) throw err;
			throw new PartialSaveError(
				written,
				cause,
				t("mcps.savedpartial", {
					saved: written.join(", "),
					failed: destinationLabel(destination, t),
					message: isExternalConflict(cause)
						? t("mcps.conflict")
						: configs.message(cause),
				}),
			);
		}
		saved.push(destinationLabel(destination, t));
	}
}
