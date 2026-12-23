import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "@/components/patterns";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
	environmentInventoryQueryKey,
	environments,
	environmentsQueryKey,
	type SshEnvironment,
} from "@/lib/ipc/environments";
import { errorCode } from "@/lib/ipc/ipc-errors";
import { ConnectionForm } from "./ConnectionForm";
import { RemoteInventoryPanel } from "./RemoteInventoryPanel";

function EnvironmentItem({
	item,
	paused,
	onEdit,
	onRemove,
}: {
	item: SshEnvironment;
	paused: boolean;
	onEdit: () => void;
	onRemove: () => void;
}) {
	const inspectQuery = useQuery({
		queryKey: environmentInventoryQueryKey(item.id),
		queryFn: () => environments.inspect(item.id),
		enabled: !paused,
		staleTime: 30_000,
	});
	const inventory = paused ? null : (inspectQuery.data ?? null);
	const loading = !paused && inspectQuery.isFetching;
	const error =
		!paused && !inspectQuery.isFetching && inspectQuery.isError
			? environments.message(inspectQuery.error)
			: "";
	return (
		<li>
			<RemoteInventoryPanel
				selected={item}
				inventory={inventory}
				loading={loading}
				error={error}
				formOpen={paused}
				onEdit={onEdit}
				onRemove={onRemove}
				onRefresh={() => void inspectQuery.refetch()}
			/>
		</li>
	);
}

export function EnvironmentSwitcher({ children }: { children: ReactNode }) {
	const { t } = useTranslation();
	const queryClient = useQueryClient();
	const [form, setForm] = useState<SshEnvironment | "new" | null>(null);
	const [removing, setRemoving] = useState<SshEnvironment | null>(null);
	const [actionError, setActionError] = useState("");
	const listQuery = useQuery({
		queryKey: environmentsQueryKey,
		queryFn: environments.list,
		staleTime: 30_000,
	});
	const removeMutation = useMutation({
		mutationFn: (id: string) => environments.remove(id),
		onMutate: async (id: string) => {
			await queryClient.cancelQueries({ queryKey: environmentsQueryKey });
			await queryClient.cancelQueries({
				queryKey: environmentInventoryQueryKey(id),
			});
			const previous =
				queryClient.getQueryData<SshEnvironment[]>(environmentsQueryKey);
			queryClient.setQueryData<SshEnvironment[]>(
				environmentsQueryKey,
				(old = []) => old.filter((item) => item.id !== id),
			);
			setRemoving(null);
			setActionError("");
			return { previous };
		},
		onSuccess: (_data, id) => {
			queryClient.removeQueries({
				queryKey: environmentInventoryQueryKey(id),
			});
		},
		onError: (err, id, context) => {
			if (errorCode(err) === "NotFound") {
				queryClient.removeQueries({
					queryKey: environmentInventoryQueryKey(id),
				});
				return;
			}
			if (context?.previous !== undefined) {
				queryClient.setQueryData(environmentsQueryKey, context.previous);
			}
			setActionError(environments.message(err));
		},
		onSettled: () => {
			void queryClient.invalidateQueries({ queryKey: environmentsQueryKey });
		},
	});
	const items = listQuery.data ?? [];
	const listLoading = listQuery.isPending;
	const error =
		actionError ||
		(listQuery.isError ? environments.message(listQuery.error) : "");

	function remove() {
		if (!removing) return;
		removeMutation.mutate(removing.id);
	}

	return (
		<div className="space-y-4">
			<div className="flex flex-wrap items-center justify-between gap-3">
				<h2
					id="environments-heading"
					className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
				>
					{t("settings.environments.heading")}
				</h2>
				<Button variant="outline" onClick={() => setForm("new")}>
					{t("environments.addsshenvironment")}
				</Button>
			</div>
			{error && (
				<Alert variant="destructive">
					<AlertDescription>{error}</AlertDescription>
				</Alert>
			)}
			{listLoading ? (
				<p role="status" className="text-sm text-muted-foreground">
					{t("environments.loadingenvironments")}
				</p>
			) : items.length === 0 && !error ? (
				<p className="text-sm text-muted-foreground">
					{t("environments.nosshenvironmentsaddedyet")}
				</p>
			) : (
				<ul
					aria-label={t("settings.environments.heading")}
					className="space-y-4"
				>
					{items.map((item) => (
						<EnvironmentItem
							key={item.id}
							item={item}
							paused={
								(form !== null && form !== "new" && form.id === item.id) ||
								removing?.id === item.id
							}
							onEdit={() => setForm(item)}
							onRemove={() => setRemoving(item)}
						/>
					))}
				</ul>
			)}
			{removing && (
				<ConfirmDialog
					open
					onOpenChange={(open) => {
						if (!open) setRemoving(null);
					}}
					title={t("environments.removesshenvironment")}
					description={t("environments.removeconfirmdescription", {
						name: removing.name,
					})}
					confirmLabel={t("environments.confirmremoval")}
					variant="destructive"
					onConfirm={remove}
				/>
			)}
			{form && (
				<ConnectionForm
					key={form === "new" ? "new" : form.id}
					initial={form === "new" ? null : form}
					onClose={() => setForm(null)}
					onChange={() => {}}
					onSaved={() => {
						setForm(null);
						setActionError("");
					}}
				/>
			)}
			{children}
		</div>
	);
}
