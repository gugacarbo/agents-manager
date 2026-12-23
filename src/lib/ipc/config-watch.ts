import { commands } from "@/bindings/tauri";
import { ipcCall } from "@/lib/ipc/ipc-errors";

/** Releases one watch reference taken by `watchConfigFile` when its editor closes. */
export async function unwatchConfigFile(path: string): Promise<void> {
	await ipcCall(() => commands.unwatchConfigFile(path));
}
