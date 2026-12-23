import { commands } from "@/bindings/tauri";
import { ipcCall } from "@/lib/ipc/ipc-errors";

export const configBackups = {
	list: (path: string) => ipcCall(() => commands.listConfigBackups(path)),
	read: (path: string, id: string) =>
		ipcCall(() => commands.readConfigBackup(path, id)),
	restore: (path: string, id: string, expectedSha256: string) =>
		ipcCall(() => commands.restoreConfigBackup(path, id, expectedSha256)),
};
