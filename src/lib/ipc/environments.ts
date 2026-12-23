import { z } from "zod";
import {
	commands,
	type SshConnection,
	type SshEnvironment as SshEnvironmentBinding,
	type SshEnvironmentDraft,
	type SshInventory as SshInventoryBinding,
} from "@/bindings/tauri";
import { i18n } from "@/lib/i18n";
import { isTauriRuntime } from "@/lib/ipc/agents";
import { formatCoreErrorMessage, ipcCall } from "@/lib/ipc/ipc-errors";

const connection = z.discriminatedUnion("mode", [
	z.object({ mode: z.literal("alias"), alias: z.string() }),
	z.object({
		mode: z.literal("manual"),
		host: z.string(),
		user: z.string(),
		port: z.number(),
	}),
]) satisfies z.ZodType<SshConnection>;
const draft = z.object({
	name: z.string(),
	connection,
}) satisfies z.ZodType<SshEnvironmentDraft>;
const environment = draft.extend({
	id: z.string(),
}) satisfies z.ZodType<SshEnvironmentBinding>;
const inventory = z.object({
	host: z.string(),
	user: z.string(),
	port: z.number(),
	claude: z.boolean(),
	codex: z.boolean(),
}) satisfies z.ZodType<SshInventoryBinding>;
const aliasDiscovery = z.object({
	aliases: z.string().array(),
	warnings: z.string().array(),
});
export type EnvironmentDraft = z.infer<typeof draft>;
export type SshEnvironment = z.infer<typeof environment>;
export type SshInventory = z.infer<typeof inventory>;
export type SshAliasDiscovery = z.infer<typeof aliasDiscovery>;
export const environmentsQueryKey = ["ssh-environments"] as const;
export const sshAliasesQueryKey = ["ssh-aliases"] as const;
export const environmentInventoryQueryKey = (id: string) =>
	["ssh-environment-inventory", id] as const;
export const environments = {
	listAliases: async (): Promise<SshAliasDiscovery> =>
		isTauriRuntime()
			? ipcCall(async () =>
					aliasDiscovery.parse(await commands.listSshAliases()),
				)
			: { aliases: [], warnings: [] },
	list: async () =>
		isTauriRuntime()
			? ipcCall(async () =>
					environment.array().parse(await commands.listSshEnvironments()),
				)
			: [],
	save: async (id: string | null, value: EnvironmentDraft) =>
		ipcCall(async () =>
			environment.parse(await commands.saveSshEnvironment(id, value)),
		),
	remove: (id: string) => ipcCall(() => commands.removeSshEnvironment(id)),
	test: async (value: EnvironmentDraft) =>
		ipcCall(async () =>
			inventory.parse(await commands.testSshConnection(value)),
		),
	inspect: async (id: string) =>
		ipcCall(async () =>
			inventory.parse(await commands.inspectSshEnvironment(id)),
		),
	message: (error: unknown) => {
		if (error instanceof Error) return error.message;
		if (typeof error === "string") return error;
		return (
			formatCoreErrorMessage(error) ??
			i18n.t("environments.validation.sshconnect")
		);
	},
};
export function validateEnvironment(value: EnvironmentDraft): string | null {
	// Mirrors the backend `valid()` predicate in crates/remote/src/ssh.rs
	// exactly, so anything accepted here is accepted there (and suggested
	// aliases from discovery satisfy the same predicate): ASCII
	// alphanumerics plus `.`, `_`, `-`, never leading with `-`, max 255
	// chars; hosts additionally allow:, [, ] and % (IPv6/zone ids).
	const validAliasOrUser = (s: string) =>
		s.length >= 1 &&
		s.length <= 255 &&
		!/^-/.test(s) &&
		/^[A-Za-z0-9._-]+$/.test(s);
	const validHost = (s: string) =>
		s.length >= 1 &&
		s.length <= 255 &&
		!/^-/.test(s) &&
		/^[A-Za-z0-9._:[\]%]+$/.test(s);
	const hasControlChar = (s: string) => {
		for (let i = 0; i < s.length; i++) {
			const code = s.charCodeAt(i);
			if (code < 32 || code === 127) return true;
		}
		return false;
	};
	if (
		!value.name.trim() ||
		value.name.length > 255 ||
		hasControlChar(value.name)
	)
		return i18n.t("environments.validation.displayname");
	if (value.connection.mode === "alias")
		return validAliasOrUser(value.connection.alias)
			? null
			: i18n.t("environments.validation.alias");
	if (
		!validHost(value.connection.host) ||
		!validAliasOrUser(value.connection.user)
	)
		return i18n.t("environments.validation.hostuser");
	if (
		!Number.isInteger(value.connection.port) ||
		value.connection.port < 1 ||
		value.connection.port > 65535
	)
		return i18n.t("environments.validation.port");
	return null;
}
