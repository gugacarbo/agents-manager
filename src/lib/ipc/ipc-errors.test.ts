import { describe, expect, it } from "vitest";
import {
	errorCode,
	formatCoreError,
	formatCoreErrorMessage,
} from "./ipc-errors";

describe("formatCoreErrorMessage", () => {
	it("formats known unit variants", () => {
		expect(formatCoreErrorMessage("ExternalConflict")).toBe(
			"File changed externally.",
		);
		expect(formatCoreErrorMessage("SecretConfirmationRequired")).toBe(
			"Literal secret confirmation required.",
		);
		expect(formatCoreErrorMessage("ProtectedField")).toBe(
			"Project settings in this shared file cannot be changed remotely.",
		);
		expect(formatCoreErrorMessage("RemoteDestinationChanged")).toBe(
			"The authenticated destination changed. Open the file again.",
		);
		expect(formatCoreErrorMessage("RemoteUnconfirmed")).toBe(
			"The remote save could not be confirmed.",
		);
		expect(formatCoreErrorMessage("UnknownVariant")).toBeNull();
	});

	it("formats every SwitcherError unit variant with a friendly message", () => {
		// Exhaustive list mirrors bindings `SwitcherError`; rollbackFailed
		// was the last variant checked to already be mapped.
		const variants = [
			"storageUnavailable",
			"keyringUnavailable",
			"operationInProgress",
			"accountNotFound",
			"cannotRemoveActiveAccount",
			"profileSnapshotMissing",
			"unauthenticated",
			"rateLimited",
			"apiUnavailable",
			"desktopNotFound",
			"desktopQuitFailed",
			"desktopLaunchFailed",
			"invalidConfig",
			"sshImportFailed",
			"rollbackFailed",
		] as const;
		for (const variant of variants) {
			const message = formatCoreErrorMessage(variant);
			expect(message, variant).not.toBeNull();
			expect(message, variant).not.toBe(variant);
			expect(errorCode(variant), variant).toBe(variant);
		}
		expect(formatCoreErrorMessage("rollbackFailed")).toContain(
			"could not be fully restored",
		);
		expect(formatCoreErrorMessage({ rollbackFailed: true })).toContain(
			"could not be fully restored",
		);
		const formatted = formatCoreError("operationInProgress") as Error & {
			code?: string;
		};
		expect(formatted.message).toContain("already in progress");
		expect(formatted.code).toBe("operationInProgress");
		expect(errorCode(formatted)).toBe("operationInProgress");
	});

	it("formats structured error variants", () => {
		expect(formatCoreErrorMessage({ IoError: { message: "disk full" } })).toBe(
			"I/O error: disk full",
		);
		expect(formatCoreErrorMessage({ Io: { message: "broken pipe" } })).toBe(
			"I/O error: broken pipe",
		);
		expect(
			formatCoreErrorMessage({ Serialization: { message: "bad json" } }),
		).toBe("Serialization error: bad json");
		expect(formatCoreErrorMessage({ InvalidPath: { path: "/bad" } })).toBe(
			"Invalid path: /bad",
		);
		expect(formatCoreErrorMessage({ NotFound: { target: "mcp.json" } })).toBe(
			"Not found: mcp.json",
		);
		expect(
			formatCoreErrorMessage({
				PermissionDenied: { message: "access denied" },
			}),
		).toBe("Permission denied: access denied");
		expect(
			formatCoreErrorMessage({ PathNotAllowed: { path: "/etc/passwd" } }),
		).toBe("Path not allowed: /etc/passwd");
		expect(
			formatCoreErrorMessage({ SyntaxError: { message: "unexpected EOF" } }),
		).toBe("Syntax error: unexpected EOF");
		expect(
			formatCoreErrorMessage({
				DuplicateProject: { root_path: "/workspace/app" },
			}),
		).toBe("Project already registered: /workspace/app");
	});

	it("appends SSH hints when kind is recognized", () => {
		expect(
			formatCoreErrorMessage({
				SshError: { kind: "host-key", message: "Host key verification failed" },
			}),
		).toBe(
			"Host key verification failed Verify and approve the host key using OpenSSH outside this app.",
		);
		expect(
			formatCoreErrorMessage({
				SshError: { kind: "unknown", message: "Custom SSH failure" },
			}),
		).toBe("Custom SSH failure");
		expect(
			formatCoreErrorMessage({
				SshError: { kind: "unknown", message: "" },
			}),
		).toBe("SSH error");
	});

	it("returns null for null, primitives, and unrecognized objects", () => {
		expect(formatCoreErrorMessage(null)).toBeNull();
		expect(formatCoreErrorMessage(42)).toBeNull();
		expect(formatCoreErrorMessage({})).toBeNull();
	});
});

describe("errorCode", () => {
	it("accepts raw unit strings, Error+code, formatted Error messages, and variant objects", () => {
		expect(errorCode("ExternalConflict")).toBe("ExternalConflict");
		expect(
			errorCode(
				Object.assign(new Error("File changed externally."), {
					code: "ExternalConflict",
				}),
			),
		).toBe("ExternalConflict");
		expect(errorCode(new Error("File changed externally."))).toBe(
			"ExternalConflict",
		);
		expect(errorCode(new Error("Literal secret confirmation required."))).toBe(
			"SecretConfirmationRequired",
		);
		expect(errorCode({ RemoteUnconfirmed: true })).toBe("RemoteUnconfirmed");
		expect(errorCode(formatCoreError("RemoteDestinationChanged"))).toBe(
			"RemoteDestinationChanged",
		);
	});

	it("recognizes structured DuplicateProject/NotFound in every wire shape", () => {
		// Normalized Error from formatCoreError (`.code` set there).
		expect(
			errorCode(
				formatCoreError({
					DuplicateProject: { id: "x", root_path: "/p" },
				}),
			),
		).toBe("DuplicateProject");
		expect(errorCode(formatCoreError({ NotFound: { target: "p1" } }))).toBe(
			"NotFound",
		);
		// Raw wire shapes and raw strings.
		expect(errorCode({ DuplicateProject: { id: "x", root_path: "/p" } })).toBe(
			"DuplicateProject",
		);
		expect(errorCode({ NotFound: { target: "p1" } })).toBe("NotFound");
		expect(errorCode("DuplicateProject")).toBe("DuplicateProject");
		expect(
			errorCode(
				Object.assign(new Error("Project already registered: /p"), {
					code: "DuplicateProject",
				}),
			),
		).toBe("DuplicateProject");
	});

	it("returns null for unknown errors", () => {
		expect(errorCode("plain failure")).toBeNull();
		expect(errorCode(new Error("boom"))).toBeNull();
		expect(errorCode(null)).toBeNull();
		expect(errorCode(42)).toBeNull();
	});
});

describe("formatCoreError", () => {
	it("returns existing Error instances untouched", () => {
		const original = new Error("boom");
		expect(formatCoreError(original)).toBe(original);
	});

	it("normalizes zod boundary failures without leaking the structural dump", async () => {
		const { z } = await import("zod");
		const failure = z.object({ ok: z.boolean() }).safeParse({ ok: "x" });
		expect(failure.success).toBe(false);
		if (!failure.success) {
			expect(formatCoreError(failure.error).message).toBe(
				"Invalid data received from the app backend.",
			);
			expect(formatCoreError(failure.error).message).not.toContain("code");
		}
		const formatted = formatCoreError("ExternalConflict");
		expect((formatted as { code?: string }).code).toBe("ExternalConflict");
	});

	it("preserves DuplicateProject id/root and NotFound code for idempotent handling", () => {
		const dup = formatCoreError({
			DuplicateProject: { id: "abc123", root_path: "/workspace/app" },
		}) as Error & {
			code?: string;
			duplicateId?: string;
			duplicateRootPath?: string;
		};
		expect(dup.message).toBe("Project already registered: /workspace/app");
		expect(dup.code).toBe("DuplicateProject");
		expect(dup.duplicateId).toBe("abc123");
		expect(dup.duplicateRootPath).toBe("/workspace/app");
		const nf = formatCoreError({
			NotFound: { target: "proj-1" },
		}) as Error & { code?: string };
		expect(nf.code).toBe("NotFound");
	});

	it("wraps core errors, plain strings, and unknown values", () => {
		expect(formatCoreError("ExternalConflict").message).toBe(
			"File changed externally.",
		);
		expect(formatCoreError("plain failure").message).toBe("plain failure");
		expect(formatCoreError({ unexpected: true }).message).toBe(
			"Unknown IPC error",
		);
	});
});
