import { scryptSync } from "node:crypto";
import { describe, expect, it } from "vitest";
import {
	effectiveUpdaterPubkey,
	formatGithubOutput,
	verifyUpdaterKeyPair,
} from "./updater-pubkey";

// Synthetic (non-real) minisign-shaped fixture: "Ed" || keynum(8) || pubkey(32)
// for the public key, and the unencrypted secret layout the verifier reads
// ("Ed" || alg(2) || keynum(8) || seed(32) || pubkey(32), 76 bytes total).
const KEYNUM = Buffer.from("keynum42");
const PUBKEY32 = Buffer.alloc(32, 7);
function pubkeyB64(keynum = KEYNUM, pubkey = PUBKEY32): string {
	const raw = Buffer.concat([Buffer.from("Ed"), keynum, pubkey]);
	const text = Buffer.from(raw).toString("base64");
	return Buffer.from(`untrusted comment: test\n${text}\n`).toString("base64");
}
function encryptedPrivkeyB64(password = "test1234"): string {
	const salt = Buffer.alloc(32, 5);
	// Encrypted blob layout: keynum(8) || seed(32) || pubkey(32) || checksum(32).
	const plain = Buffer.concat([
		KEYNUM,
		Buffer.alloc(32, 3),
		PUBKEY32,
		Buffer.alloc(32, 9),
	]);
	const stream = scryptSync(password, salt, plain.length, {
		N: 32768,
		r: 8,
		p: 1,
		maxmem: 1536 * 1024 * 1024,
	});
	const encrypted = Buffer.from(
		plain.map((byte, index) => byte ^ (stream[index] ?? 0)),
	);
	const opsLimit = Buffer.alloc(8);
	opsLimit.writeBigUInt64LE(1048576n);
	const memLimit = Buffer.alloc(8);
	memLimit.writeBigUInt64LE(33554432n);
	const raw = Buffer.concat([
		Buffer.from("EdScB2"),
		salt,
		opsLimit,
		memLimit,
		encrypted,
	]);
	const inner = `untrusted comment: rsign encrypted secret key: test\n${Buffer.from(raw).toString("base64")}\n`;
	return Buffer.from(inner).toString("base64");
}

function privkeyB64(keynum = KEYNUM, pubkey = PUBKEY32): string {
	const raw = Buffer.concat([
		Buffer.from("Ed"),
		Buffer.from([0, 0]),
		keynum,
		Buffer.alloc(32, 3),
		pubkey,
	]);
	return Buffer.from(raw).toString("base64");
}

describe("effectiveUpdaterPubkey", () => {
	it("prefers the config pubkey over the secret (build precedent)", () => {
		expect(effectiveUpdaterPubkey("conf-key", "secret-key")).toEqual({
			pubkey: "conf-key",
			source: "config",
		});
	});

	it("falls back to the secret only when the config has none", () => {
		expect(effectiveUpdaterPubkey("", "secret-key")?.source).toBe("secret");
		expect(effectiveUpdaterPubkey(undefined, "  ")).toBeNull();
	});

	it("treats whitespace-only config/secret as absent (trim)", () => {
		expect(effectiveUpdaterPubkey("  \n ", " secret-key ")?.source).toBe(
			"secret",
		);
		expect(effectiveUpdaterPubkey(" conf-key ", "secret")?.pubkey).toBe(
			"conf-key",
		);
	});

	it("formats the pubkey as a multiline-safe GitHub output block", () => {
		expect(formatGithubOutput(" line1\nline2 ")).toBe(
			"updater_pubkey<<updater-pubkey-eof\nline1\nline2\nupdater-pubkey-eof\n",
		);
	});
});

describe("verifyUpdaterKeyPair", () => {
	it("verifies a Tauri signer key file (base64 of minisign text)", () => {
		const inner = `untrusted comment: rsign encrypted secret key: test\n${privkeyB64()}\n`;
		const wrapped = Buffer.from(inner).toString("base64");
		expect(verifyUpdaterKeyPair(wrapped, pubkeyB64())).toEqual({
			source: "derived",
		});
	});

	it("verifies a password-encrypted Tauri signer key by decryption", () => {
		expect(
			verifyUpdaterKeyPair(encryptedPrivkeyB64(), pubkeyB64(), "test1234"),
		).toEqual({ source: "keynum" });
		expect(() =>
			verifyUpdaterKeyPair(encryptedPrivkeyB64(), pubkeyB64(), "wrong"),
		).toThrow(/encrypted secret key/);
		// Production-strength scrypt, run several times: slow by design.
	}, 60_000);

	it("verifies a synthetic matching pair by derivation", () => {
		expect(verifyUpdaterKeyPair(privkeyB64(), pubkeyB64())).toEqual({
			source: "derived",
		});
	});

	it("rejects a mismatched keynum even when a secret pubkey would match", () => {
		// The secret-side pubkey matches the private key, but the config
		// (which the build embeds) carries a different keynum: must fail.
		expect(() =>
			verifyUpdaterKeyPair(privkeyB64(), pubkeyB64(Buffer.from("otherkey"))),
		).toThrow(/keynum/);
	});
});
