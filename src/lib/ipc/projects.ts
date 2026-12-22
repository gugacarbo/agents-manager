import { open } from "@tauri-apps/plugin-dialog";
import { z } from "zod";
import { commands, type ProjectSummary } from "@/bindings/tauri";
import { formatCoreError, ipcCall } from "@/lib/ipc/ipc-errors";
import { isTauriRuntime } from "./agents";

const projectSchema = z.object({
	id: z.string(),
	name: z.string(),
	rootPath: z.string(),
	addedAt: z.string(),
	available: z.boolean(),
}) satisfies z.ZodType<ProjectSummary>;
export type Project = z.infer<typeof projectSchema>;
export const projectsQueryKey = ["projects"] as const;
export const projects = {
	pickFolder: async (): Promise<string | null> => {
		if (!isTauriRuntime()) return null;
		return open({ directory: true, multiple: false });
	},
	list: async () =>
		ipcCall(async () =>
			projectSchema.array().parse(await commands.listProjects()),
		),
	register: async (path: string) =>
		ipcCall(async () =>
			projectSchema.parse(await commands.registerProject(path)),
		),
	remove: (id: string) => ipcCall(() => commands.removeProject(id)),
	message: (error: unknown) => formatCoreError(error).message,
};
