import { describe, expect, it } from "vitest";
import { formatCoreError, formatCoreErrorMessage } from "./ipc-errors";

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

describe("formatCoreError", () => {
	it("returns existing Error instances untouched", () => {
		const original = new Error("boom");
		expect(formatCoreError(original)).toBe(original);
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
