import { homeDir } from "@tauri-apps/api/path";
import { isTauriRuntime } from "./agents";

export async function getHomeDirectory(): Promise<string | undefined> {
	if (!isTauriRuntime()) return undefined;
	try {
		const directory = await homeDir();
		return typeof directory === "string" && directory.length > 0
			? directory
			: undefined;
	} catch {
		return undefined;
	}
}
