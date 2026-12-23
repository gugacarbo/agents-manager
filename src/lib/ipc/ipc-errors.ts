// cspell:ignore sshhints invaliddata
import { ZodError } from "zod";
import type { CoreError, SwitcherError } from "@/bindings/tauri";
import { i18n } from "@/lib/i18n";

/** Message used when a backend payload fails boundary validation (no zod dump). */
export function invalidIpcDataMessage(): string {
	return i18n.t("ipc.invaliddata");
}

/** Read through getters so each message follows the current language. */
function localized<K extends string>(
	group: "sshhints" | "core" | "switcher",
	codes: Record<K, true>,
): Record<K, string> {
	const messages = {} as Record<K, string>;
	for (const code of Object.keys(codes) as K[]) {
		Object.defineProperty(messages, code, {
			enumerable: true,
			get: () => i18n.t(`ipc.${group}.${code}` as "ipc.invaliddata"),
		});
	}
	return messages;
}

const SSH_ERROR_HINTS: Record<string, string> = localized("sshhints", {
	"host-key": true,
	authentication: true,
	"client-unavailable": true,
	timeout: true,
	connection: true,
});

const CORE_UNIT_MESSAGES = localized<Extract<CoreError, string>>("core", {
	ExternalConflict: true,
	SecretConfirmationRequired: true,
	ProtectedField: true,
	RemoteDestinationChanged: true,
	RemoteUnconfirmed: true,
	RuleContentHasMarker: true,
});

/**
 * Friendly messages for every unit `SwitcherError` variant (bindings type
 * `SwitcherError`). `satisfies Record<SwitcherError, string>` makes a new
 * Rust variant without a message here a compile error. Canonical home is
 * this module (lowest layer); `claude-accounts.ts` reuses it instead of
 * duplicating the map. The ~35 commands still returning free-form `String`
 * errors are a larger typed-enum migration — tracked debt, intentionally
 * not churned here; unknown strings keep passing through as the message.
 */
export const SWITCHER_ERROR_MESSAGES = localized<SwitcherError>("switcher", {
	storageUnavailable: true,
	keyringUnavailable: true,
	operationInProgress: true,
	accountNotFound: true,
	cannotRemoveActiveAccount: true,
	profileSnapshotMissing: true,
	unauthenticated: true,
	rateLimited: true,
	apiUnavailable: true,
	desktopNotFound: true,
	desktopQuitFailed: true,
	desktopLaunchFailed: true,
	invalidConfig: true,
	sshImportFailed: true,
	rollbackFailed: true,
	desktopUnrecognized: true,
});

function codeForMessage(message: string): string | null {
	const entry = [
		...Object.entries(CORE_UNIT_MESSAGES),
		...Object.entries(SWITCHER_ERROR_MESSAGES),
	].find(([, text]) => text === message);
	return entry?.[0] ?? null;
}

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
		return codeForMessage(err.message);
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
		return i18n.t("ipc.prefixed.io", { detail: ioMessage });
	}

	const serializationMessage = readStringProperty(
		record.Serialization,
		"message",
	);
	if (serializationMessage !== null) {
		return i18n.t("ipc.prefixed.serialization", {
			detail: serializationMessage,
		});
	}

	const invalidPath = readStringProperty(record.InvalidPath, "path");
	if (invalidPath !== null) {
		return i18n.t("ipc.prefixed.invalidpath", { detail: invalidPath });
	}

	const notFoundTarget = readStringProperty(record.NotFound, "target");
	if (notFoundTarget !== null) {
		return i18n.t("ipc.prefixed.notfound", { detail: notFoundTarget });
	}

	const permissionDeniedMessage = readStringProperty(
		record.PermissionDenied,
		"message",
	);
	if (permissionDeniedMessage !== null) {
		return i18n.t("ipc.prefixed.permissiondenied", {
			detail: permissionDeniedMessage,
		});
	}

	const pathNotAllowed = readStringProperty(record.PathNotAllowed, "path");
	if (pathNotAllowed !== null) {
		return i18n.t("ipc.prefixed.pathnotallowed", { detail: pathNotAllowed });
	}

	const syntaxMessage = readStringProperty(record.SyntaxError, "message");
	if (syntaxMessage !== null) {
		return i18n.t("ipc.prefixed.syntax", { detail: syntaxMessage });
	}

	const duplicateRootPath = readStringProperty(
		record.DuplicateProject,
		"root_path",
	);
	if (duplicateRootPath !== null) {
		return i18n.t("ipc.prefixed.duplicateproject", {
			detail: duplicateRootPath,
		});
	}

	const markersPath = readStringProperty(record.MalformedRuleMarkers, "path");
	if (markersPath !== null) {
		const { line } = record.MalformedRuleMarkers as { line?: unknown };
		return i18n.t("ipc.prefixed.rulemarkers", {
			path: markersPath,
			line: String(line),
		});
	}

	const sshMessage = readStringProperty(record.SshError, "message");
	if (sshMessage !== null) {
		const kind = readStringProperty(record.SshError, "kind") ?? "";
		const hint = Object.hasOwn(SSH_ERROR_HINTS, kind)
			? SSH_ERROR_HINTS[kind]
			: undefined;
		return (
			[sshMessage, hint].filter(Boolean).join(" ") || i18n.t("ipc.fallback.ssh")
		);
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
	return new Error(i18n.t("ipc.fallback.unknown"));
}

/** Runs an IPC call, normalizing any rejection through `formatCoreError`. */
export async function ipcCall<T>(run: () => Promise<T>): Promise<T> {
	try {
		return await run();
	} catch (err) {
		throw formatCoreError(err);
	}
}
