import { commands } from "@/bindings/tauri";
import { isTauriRuntime } from "./agents";

/** Tells the install smoke test that the UI mounted; a no-op unless it is running it. */
export async function reportSmokeReady(): Promise<void> {
	if (!isTauriRuntime()) {
		return;
	}
	await commands.reportSmokeReady();
}
