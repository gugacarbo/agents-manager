import { ZodError } from "zod";
import type { CoreError, SwitcherError } from "@/bindings/tauri";
import { i18n } from "@/lib/i18n";

/** Message used when a backend payload fails boundary validation (no zod dump). */
export function invalidIpcDataMessage(): string {
	return i18n.t("ipc.invaliddata");
}

const SSH_ERROR_HINTS: Record<string, string> = {
	"host-key": "Verify and approve the host key using OpenSSH outside this app.",
	authentication:
		"Configure non-interactive authentication in OpenSSH outside this app.",
	"client-unavailable": "Install the OpenSSH client and ensure ssh is in PATH.",
	timeout: "Check connectivity and the OpenSSH configuration, then try again.",
	connection:
		"Check the host, port, and OpenSSH configuration, then try again.",
};

const CORE_UNIT_MESSAGES: Record<Extract<CoreError, string>, string> = {
	ExternalConflict: "File changed externally.",
	SecretConfirmationRequired: "Literal secret confirmation required.",
	ProtectedField:
		"Project settings in this shared file cannot be changed remotely.",
	RemoteDestinationChanged:
		"The authenticated destination changed. Open the file again.",
	RemoteUnconfirmed: "The remote save could not be confirmed.",
};

/**
 * Friendly messages for every unit `SwitcherError` variant (bindings type
 * `SwitcherError`). `satisfies Record<SwitcherError, string>` makes a new
 * Rust variant without a message here a compile error. Canonical home is
 * this module (lowest layer); `claude-accounts.ts` reuses it instead of
 * duplicating the map. The ~35 commands still returning free-form `String`
 * errors are a larger typed-enum migration — tracked debt, intentionally
 * not churned here; unknown strings keep passing through as the message.
 */
export const SWITCHER_ERROR_MESSAGES = {
	storageUnavailable:
		"Local account storage is unavailable. Check access to the app data directory.",
	keyringUnavailable:
		"Could not access the system keyring. Unlock it and try again.",
	operationInProgress:
		"Another Claude Desktop account operation is already in progress. Try again shortly.",
	accountNotFound:
		"This account is no longer saved. Refresh the list and try again.",
	cannotRemoveActiveAccount:
		"Cannot remove the currently active account. Switch to another account first.",
	profileSnapshotMissing:
		"Saved sign-in snapshot is missing for this account. Remove it and add it again.",
	unauthenticated:
		"No valid Claude Desktop sign-in was found. Sign in to Claude Desktop and try again.",
	rateLimited:
		"Anthropic API rate limit reached. Wait a few minutes before refreshing again.",
	apiUnavailable:
		"Anthropic API is currently unavailable. Check your connection and try again.",
	desktopNotFound: "Could not find the Claude Desktop application.",
	desktopQuitFailed:
		"Claude Desktop did not close in time. Close it manually and try again.",
	desktopLaunchFailed:
		"Could not launch Claude Desktop. Check your installation and try again.",
	invalidConfig: "Claude Desktop configuration is unreadable or invalid.",
	sshImportFailed:
		"Could not import SSH chats. Check your SSH hosts and try again.",
	rollbackFailed:
		"The account change failed and the previous sign-in could not be fully restored. Check Claude Desktop before trying again.",
	desktopUnrecognized:
		"Claude Desktop seems to be open but could not be closed automatically. Close it and try again.",
} satisfies Record<SwitcherError, string>;

const UNIT_MESSAGE_TO_CODE: ReadonlyMap<string, string> = new Map(
	[
		...Object.entries(CORE_UNIT_MESSAGES),
		...Object.entries(SWITCHER_ERROR_MESSAGES),
	].map(([code, message]) => [message, code]),
);

function isUnitCode(value: unknown): value is Extract<CoreError, string> {
	return typeof value === "string" && Object.hasOwn(CORE_UNIT_MESSAGES, value);
}

function isSwitcherCode(value: unknown): value is SwitcherError {
	return (
		typeof value === "string" && Object.hasOwn(SWITCHER_ERROR_MESSAGES, value)
	);
}

function isAnyUnitCode(value: unknown): value is string {
	return isUnitCode(value) || isSwitcherCode(value);
}

/**
 * Structured `CoreError` variants that `formatCoreError` surfaces as
 * `.code` on the normalized `Error` (they are not unit variants, so they
 * have no friendly-message entry). Recognizing them here lets callers
 * branch on `errorCode(err)` — for raw wire shapes (`{DuplicateProject:
 * {...}}`, `{NotFound: {...}}`), raw strings, and normalized errors —
 * instead of reading `.code` off the error by hand.
 */
const STRUCTURED_ERROR_CODES: ReadonlySet<string> = new Set([
	"DuplicateProject",
	"NotFound",
]);

function isStructuredCode(value: unknown): value is string {
	return typeof value === "string" && STRUCTURED_ERROR_CODES.has(value);
}

function isAnyErrorCode(value: unknown): value is string {
	return isAnyUnitCode(value) || isStructuredCode(value);
}

/**
 * Stable code for a unit CoreError (or unit `SwitcherError`) regardless of
 * wire shape: raw string,
 * `Error` with `.code` (what `formatCoreError` produces), an `Error` whose
 * message is the formatted unit message, or a single-key variant object.
 * Returns `null` for anything else. Callers must compare through this
 * helper — `err === "ExternalConflict"` breaks once `ipcCall` normalizes.
 */
export function errorCode(err: unknown): string | null {
	if (isAnyErrorCode(err)) {
		return err;
	}
	if (typeof err !== "object" || err === null) {
		return null;
	}
	const code = (err as { code?: unknown }).code;
	if (isAnyErrorCode(code)) {
		return code;
	}
	if (err instanceof Error) {
		return UNIT_MESSAGE_TO_CODE.get(err.message) ?? null;
	}
	for (const key of Object.keys(err)) {
		if (isAnyErrorCode(key)) {
			return key;
		}
	}
	return null;
}

function readStringProperty(value: unknown, key: string): string | null {
	if (typeof value !== "object" || value === null) {
		return null;
	}
	const record = value as Record<string, unknown>;
	return typeof record[key] === "string" ? record[key] : null;
}

export function formatCoreErrorMessage(err: unknown): string | null {
	if (typeof err === "string") {
		if (Object.hasOwn(CORE_UNIT_MESSAGES, err)) {
			return CORE_UNIT_MESSAGES[err as Extract<CoreError, string>];
		}
		if (isSwitcherCode(err)) {
			return SWITCHER_ERROR_MESSAGES[err];
		}
		return null;
	}

	if (typeof err !== "object" || err === null) {
		return null;
	}

	const record = err as Record<string, unknown>;

	const ioMessage =
		readStringProperty(record.IoError, "message") ??
		readStringProperty(record.Io, "message");
	if (ioMessage !== null) {
		return `I/O error: ${ioMessage}`;
	}

	const serializationMessage = readStringProperty(
		record.Serialization,
		"message",
	);
	if (serializationMessage !== null) {
		return `Serialization error: ${serializationMessage}`;
	}

	const invalidPath = readStringProperty(record.InvalidPath, "path");
	if (invalidPath !== null) {
		return `Invalid path: ${invalidPath}`;
	}

	const notFoundTarget = readStringProperty(record.NotFound, "target");
	if (notFoundTarget !== null) {
		return `Not found: ${notFoundTarget}`;
	}

	const permissionDeniedMessage = readStringProperty(
		record.PermissionDenied,
		"message",
	);
	if (permissionDeniedMessage !== null) {
		return `Permission denied: ${permissionDeniedMessage}`;
	}

	const pathNotAllowed = readStringProperty(record.PathNotAllowed, "path");
	if (pathNotAllowed !== null) {
		return `Path not allowed: ${pathNotAllowed}`;
	}

	const syntaxMessage = readStringProperty(record.SyntaxError, "message");
	if (syntaxMessage !== null) {
		return `Syntax error: ${syntaxMessage}`;
	}

	const duplicateRootPath = readStringProperty(
		record.DuplicateProject,
		"root_path",
	);
	if (duplicateRootPath !== null) {
		return `Project already registered: ${duplicateRootPath}`;
	}

	const sshMessage = readStringProperty(record.SshError, "message");
	if (sshMessage !== null) {
		const kind = readStringProperty(record.SshError, "kind") ?? "";
		const hint = Object.hasOwn(SSH_ERROR_HINTS, kind)
			? SSH_ERROR_HINTS[kind]
			: undefined;
		return [sshMessage, hint].filter(Boolean).join(" ") || "SSH error";
	}

	// Single-key unit variant objects (defensive; bindings use raw strings).
	for (const key of Object.keys(record)) {
		if (isSwitcherCode(key)) {
			return SWITCHER_ERROR_MESSAGES[key];
		}
	}

	return null;
}

export function formatCoreError(err: unknown): Error {
	if (err instanceof ZodError) {
		return new Error(invalidIpcDataMessage());
	}
	if (err instanceof Error) {
		return err;
	}
	const coreMessage = formatCoreErrorMessage(err);
	if (coreMessage !== null) {
		const formatted = new Error(coreMessage) as Error & {
			code?: string;
			duplicateId?: string;
			duplicateRootPath?: string;
		};
		const code = errorCode(err);
		if (code !== null) {
			formatted.code = code;
		}
		// Structured variants carry fields `errorCode` cannot represent;
		// surface them so callers can act idempotently (e.g. pointing at
		// the already-registered project).
		if (typeof err === "object" && err !== null) {
			const record = err as Record<string, unknown>;
			const duplicateId = readStringProperty(record.DuplicateProject, "id");
			if (duplicateId !== null) {
				formatted.code = "DuplicateProject";
				formatted.duplicateId = duplicateId;
				formatted.duplicateRootPath =
					readStringProperty(record.DuplicateProject, "root_path") ?? undefined;
			} else if (readStringProperty(record.NotFound, "target") !== null) {
				formatted.code = "NotFound";
			}
		}
		return formatted;
	}
	if (typeof err === "string") {
		return new Error(err);
	}
	return new Error("Unknown IPC error");
}

/** Runs an IPC call, normalizing any rejection through `formatCoreError`. */
export async function ipcCall<T>(run: () => Promise<T>): Promise<T> {
	try {
		return await run();
	} catch (err) {
		throw formatCoreError(err);
	}
}
