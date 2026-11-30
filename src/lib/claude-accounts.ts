import { z } from "zod";
import {
	type AccountError,
	type AccountStatus_Serialize,
	type ClaudeAccount,
	commands,
	type DesktopQuotaProfile_Serialize,
	type DesktopQuotaRefresh_Serialize,
	type DesktopQuotaState_Serialize,
	type DesktopQuotaWindow_Serialize,
} from "@/bindings/tauri";
import { formatCoreError } from "@/lib/ipc-errors";

export type {
	AccountError,
	AccountStatus_Serialize,
	ClaudeAccount,
	DesktopQuotaProfile_Serialize,
	DesktopQuotaRefresh_Serialize,
	DesktopQuotaState_Serialize,
	DesktopQuotaWindow_Serialize,
};

const claudeAccountSchema = z.object({
	id: z.string(),
	displayName: z.string(),
}) satisfies z.ZodType<ClaudeAccount>;

const accountErrorSchema = z.enum([
	"invalidDisplayName",
	"profileNotFound",
	"storageUnavailable",
	"cliUnavailable",
	"statusTimeout",
	"statusInvalid",
	"terminalUnavailable",
	"loginFailed",
]) satisfies z.ZodType<AccountError>;

const accountStatusSchema = z
	.object({
		profileId: z.string(),
		state: z.enum([
			"pending",
			"connected",
			"disconnected",
			"verificationFailed",
		]),
		errorCode: accountErrorSchema.nullish(),
	})
	.transform(
		({ profileId, state, errorCode }): AccountStatus_Serialize =>
			errorCode == null
				? { profileId, state }
				: { profileId, state, errorCode },
	);

export async function listClaudeAccounts(): Promise<ClaudeAccount[]> {
	try {
		return claudeAccountSchema
			.array()
			.parse(await commands.listClaudeAccounts());
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function createClaudeAccount(
	displayName: string,
): Promise<ClaudeAccount> {
	try {
		return claudeAccountSchema.parse(
			await commands.createClaudeAccount(displayName),
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function startClaudeAccountLogin(
	profileId: string,
): Promise<AccountStatus_Serialize> {
	try {
		return accountStatusSchema.parse(
			await commands.startClaudeAccountLogin(profileId),
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function getClaudeAccountStatus(
	profileId: string,
): Promise<AccountStatus_Serialize> {
	try {
		return accountStatusSchema.parse(
			await commands.getClaudeAccountStatus(profileId),
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function listClaudeDesktopQuotaProfiles(): Promise<
	DesktopQuotaProfile_Serialize[]
> {
	try {
		return await commands.listClaudeDesktopQuotaProfiles();
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function createClaudeDesktopQuotaProfile(): Promise<DesktopQuotaProfile_Serialize> {
	try {
		return await commands.createClaudeDesktopQuotaProfile();
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function openClaudeDesktopQuotaLogin(
	profileId: string,
): Promise<null> {
	try {
		return await commands.openClaudeDesktopQuotaLogin(profileId);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function openClaudeDesktopQuotaProfile(
	profileId: string,
): Promise<null> {
	try {
		return await commands.openClaudeDesktopQuotaProfile(profileId);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function linkClaudeDesktopQuotaAccount(
	profileId: string,
): Promise<DesktopQuotaProfile_Serialize> {
	try {
		return await commands.linkClaudeDesktopQuotaAccount(profileId);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function refreshClaudeDesktopQuota(
	profileId: string,
): Promise<DesktopQuotaRefresh_Serialize> {
	try {
		return await commands.refreshClaudeDesktopQuota(profileId);
	} catch (err) {
		throw formatCoreError(err);
	}
}

const desktopConversationsSchema = z.object({
	sessions: z.array(
		z.object({
			id: z.string(),
			title: z.string(),
			origin: z.string(),
			available: z.boolean(),
			reason: z.string().nullable(),
		}),
	),
	unavailableOrigins: z.array(z.string()),
});

const conversationResultsSchema = z.array(
	z.object({
		id: z.string(),
		status: z.enum(["imported", "skipped", "unavailable"]),
		reason: z.string().nullable(),
	}),
);

export type DesktopConversationList = z.infer<
	typeof desktopConversationsSchema
>;
export type DesktopConversationResult = z.infer<
	typeof conversationResultsSchema
>[number];

export async function listClaudeDesktopConversations(
	sourceProfileId: string,
	destinationProfileId: string,
): Promise<DesktopConversationList> {
	try {
		return desktopConversationsSchema.parse(
			await commands.listClaudeDesktopConversations(
				sourceProfileId,
				destinationProfileId,
			),
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function importClaudeDesktopConversations(
	sourceProfileId: string,
	destinationProfileId: string,
	sessionIds: string[],
): Promise<DesktopConversationResult[]> {
	try {
		return conversationResultsSchema.parse(
			await commands.importClaudeDesktopConversations(
				sourceProfileId,
				destinationProfileId,
				sessionIds,
			),
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}

const preferencePreviewSchema = z.object({
	reviewId: z.string(),
	destinations: z.array(
		z.object({
			destinationId: z.string(),
			items: z.array(
				z.object({
					fieldId: z.string(),
					current: z.string(),
					proposed: z.string(),
					availability: z.enum(["available", "unchanged", "blocked"]),
					exception: z.boolean(),
					reason: z.string().nullable(),
				}),
			),
			reason: z.string().nullable(),
		}),
	),
	versions: z.array(
		z.object({
			profileId: z.string(),
			file: z.string(),
			sha256: z.string().nullable(),
		}),
	),
});

const preferenceApplySchema = z.object({
	operationId: z.string(),
	destinations: z.array(
		z.object({
			destinationId: z.string(),
			status: z.enum([
				"applied",
				"rolled_back",
				"recovery_pending",
				"rejected",
			]),
			applied: z.array(z.string()),
			stale: z.array(z.string()),
			conflicts: z.array(z.string()),
			reason: z.string().nullable(),
		}),
	),
});

const preferenceUndoSchema = z.object({
	restored: z.array(z.string()),
	conflicts: z.array(z.string()),
});

export type DesktopPreferencePreview = z.infer<typeof preferencePreviewSchema>;
export type DesktopPreferenceApply = z.infer<typeof preferenceApplySchema>;
export type DesktopPreferenceUndo = z.infer<typeof preferenceUndoSchema>;

export async function previewClaudeDesktopPreferences(
	referenceId: string,
	destinationIds: string[],
): Promise<DesktopPreferencePreview> {
	try {
		return preferencePreviewSchema.parse(
			await commands.previewClaudeDesktopPreferences(
				referenceId,
				destinationIds,
			),
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function setClaudeDesktopPreferenceException(
	reviewId: string,
	destinationId: string,
	fieldId: string,
	enabled: boolean,
): Promise<null> {
	try {
		return await commands.setClaudeDesktopPreferenceException(
			reviewId,
			destinationId,
			fieldId,
			enabled,
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function applyClaudeDesktopPreferences(
	reviewId: string,
	selection: Record<string, string[]>,
): Promise<DesktopPreferenceApply> {
	try {
		return preferenceApplySchema.parse(
			await commands.applyClaudeDesktopPreferences(reviewId, selection),
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function undoClaudeDesktopPreferences(
	operationId: string,
	destinationId: string,
): Promise<DesktopPreferenceUndo> {
	try {
		return preferenceUndoSchema.parse(
			await commands.undoClaudeDesktopPreferences(operationId, destinationId),
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}
