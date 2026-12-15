/**
 * Updater pubkey resolution shared by the release workflow and tests.
 *
 * Precedence mirrors the build job: `tauri.conf.json` wins, and the
 * `TAURI_SIGNING_PUBLIC_KEY` secret is only injected into the config when
 * the config has no pubkey. Verifying the secret first (the old inline
 * YAML order) could approve a pair whose pubkey is never embedded.
 */
import { scryptSync } from "node:crypto";

export function effectiveUpdaterPubkey(
	confPubkey: string | undefined | null,
	secretPubkey: string | undefined | null,
): { pubkey: string; source: "config" | "secret" } | null {
	const conf = (confPubkey ?? "").trim();
	if (conf) {
		return { pubkey: conf, source: "config" };
	}
	const secret = (secretPubkey ?? "").trim();
	if (secret) {
		return { pubkey: secret, source: "secret" };
	}
	return null;
}

/**
 * Formats the effective pubkey as a multiline-safe GitHub Actions output
 * block (pubkeys may contain internal newlines). Consumed by the build job
 * to assert the embedded pubkey matches the one verified in prepare.
 */
export function formatGithubOutput(pubkey: string): string {
	const delimiter = "updater-pubkey-eof";
	return `updater_pubkey<<${delimiter}\n${pubkey.trim()}\n${delimiter}\n`;
}

/**
 * Decodes a configured secret key. Tauri signer key files store the base64
 * of the minisign text (`untrusted comment: ...\n<base64>\n`), so unwrap
 * that envelope; a raw base64 secret line is used as-is.
 */
function decodeMinisignSecretKey(configured: string): Buffer {
	const decoded = Buffer.from(configured, "base64");
	const text = decoded.toString("utf8");
	if (!text.startsWith("untrusted comment:")) {
		return decoded;
	}
	const line = text
		.split("\n")
		.map((entry) => entry.trim())
		.filter(Boolean)
		.pop();
	if (!line) {
		throw new Error("Configured secret key is empty.");
	}
	return Buffer.from(line, "base64");
}

function decodeMinisignEd25519Pubkey(configured: string): Buffer {
	const text = Buffer.from(configured.replace(/\s+/g, ""), "base64").toString(
		"utf8",
	);
	const line = text
		.split("\n")
		.map((l) => l.trim())
		.filter(Boolean)
		.pop();
	if (!line) {
		throw new Error("Configured updater pubkey is empty.");
	}
	const raw = Buffer.from(line, "base64");
	if (raw.length !== 42 || raw.subarray(0, 2).toString() !== "Ed") {
		throw new Error(
			"Configured updater pubkey is not a minisign Ed25519 public key.",
		);
	}
	return raw;
}

/**
 * Decrypts an rsign/minisign encrypted secret key ("EdScB2" header, 32-byte
 * scrypt salt, ops/memlimit u64 fields, then the XOR-encrypted
 * keynum||secret||pubkey blob) and returns the plaintext only when its
 * embedded pubkey matches the configured one. Candidate `N` values derive
 * from the stored limits (libsodium-style: `limit / (128 * r)`), with the
 * interactive default as a fallback.
 */
function decryptEncryptedSecretKey(
	privRaw: Buffer,
	password: string,
	pubRaw: Buffer,
): Buffer | null {
	const salt = privRaw.subarray(6, 38);
	const opsLimit = Number(privRaw.readBigUInt64LE(38));
	const memLimit = Number(privRaw.readBigUInt64LE(46));
	const encrypted = privRaw.subarray(54);
	const candidates = [
		...new Set([memLimit / 1024, 32768, opsLimit / 1024, 1048576]),
	].filter((n) => Number.isInteger(n) && n >= 1024 && (n & (n - 1)) === 0);
	for (const N of candidates) {
		let stream: Buffer;
		try {
			stream = scryptSync(password, salt, encrypted.length, {
				N,
				r: 8,
				p: 1,
				maxmem: 1536 * 1024 * 1024,
			});
		} catch {
			continue;
		}
		const decrypted = Buffer.from(
			encrypted.map((byte, index) => byte ^ (stream[index] ?? 0)),
		);
		// Blob layout: keynum(8) || seed(32) || pubkey(32) || checksum(32).
		const derivedPub = Buffer.concat([
			Buffer.from("Ed"),
			decrypted.subarray(0, 8),
			decrypted.subarray(40, 72),
		]);
		if (derivedPub.equals(pubRaw)) {
			return decrypted;
		}
	}
	return null;
}

/**
 * Verifies a minisign secret key matches the configured public key.
 * Unencrypted keys are compared byte-for-byte against the derived pubkey;
 * password-encrypted keys can only be matched by key number.
 */
export function verifyUpdaterKeyPair(
	privB64: string | undefined | null,
	configuredPubkey: string,
	password = "",
): { source: "derived" | "keynum" } {
	const privText = (privB64 ?? "").replace(/\s+/g, "");
	if (!privText) {
		throw new Error("Missing TAURI_SIGNING_PRIVATE_KEY.");
	}
	const pubRaw = decodeMinisignEd25519Pubkey(configuredPubkey);
	const privRaw = decodeMinisignSecretKey(privText);
	if (privRaw.length < 76 || privRaw.subarray(0, 2).toString() !== "Ed") {
		throw new Error("TAURI_SIGNING_PRIVATE_KEY is not a minisign secret key.");
	}
	// Password-encrypted keys ("Ed" + "Sc" KDF): the keynum only exists
	// inside the scrypt-decrypted blob, so decrypt and match the pubkey.
	if (privRaw[2] === 0x53 && privRaw[3] === 0x63) {
		if (!decryptEncryptedSecretKey(privRaw, password, pubRaw)) {
			throw new Error(
				"Updater key pair mismatch: encrypted secret key does not decrypt to the configured pubkey (check TAURI_SIGNING_PRIVATE_KEY_PASSWORD).",
			);
		}
		return { source: "keynum" };
	}
	const privKeynum = privRaw.subarray(4, 12);
	const pubKeynum = pubRaw.subarray(2, 10);
	if (!privKeynum.equals(pubKeynum)) {
		throw new Error(
			"Updater key pair mismatch: private keynum does not match the effectively configured pubkey.",
		);
	}
	// Unencrypted minisign layout: pubkey is seed[0:32]||pubkey[32:64]
	// at offset 12, so the public key can be derived and compared.
	const derived = Buffer.concat([
		Buffer.from("Ed"),
		privKeynum,
		privRaw.subarray(44, 76),
	]);
	if (derived.equals(pubRaw)) {
		return { source: "derived" };
	}
	if (privRaw[2] === 1) {
		throw new Error(
			"Derived pubkey from private key does not match configured pubkey.",
		);
	}
	return { source: "keynum" };
}

if (import.meta.main) {
	const { readFileSync } = await import("node:fs");
	const conf = JSON.parse(
		readFileSync("src-tauri/tauri.conf.json", "utf8"),
	) as { plugins?: { updater?: { pubkey?: string } } };
	const effective = effectiveUpdaterPubkey(
		conf.plugins?.updater?.pubkey,
		process.env.TAURI_SIGNING_PUBLIC_KEY,
	);
	if (!effective) {
		console.error(
			"::error::Set plugins.updater.pubkey in src-tauri/tauri.conf.json or provide TAURI_SIGNING_PUBLIC_KEY secret.",
		);
		process.exit(1);
	}
	try {
		const result = verifyUpdaterKeyPair(
			process.env.TAURI_SIGNING_PRIVATE_KEY,
			effective.pubkey,
			process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? "",
		);
		console.log(
			`Updater key pair verified (${result.source}) against pubkey from ${effective.source} — the source the build embeds.`,
		);
		const outputArg = process.argv.indexOf("--github-output");
		const outputPath =
			outputArg >= 0 ? process.argv[outputArg + 1] : process.env.GITHUB_OUTPUT;
		if (outputPath) {
			const { appendFileSync } = await import("node:fs");
			appendFileSync(outputPath, formatGithubOutput(effective.pubkey));
		}
	} catch (err) {
		console.error(
			`::error::${err instanceof Error ? err.message : String(err)}`,
		);
		process.exit(1);
	}
}
