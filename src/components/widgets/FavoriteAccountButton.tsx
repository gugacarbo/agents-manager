import { Star } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
	toggleFavoriteAccount,
	useFavoriteAccounts,
} from "@/lib/hooks/favorite-accounts";

export function FavoriteAccountButton({
	id,
	name,
}: {
	id: string;
	name: string;
}) {
	const { t } = useTranslation();
	const favorite = useFavoriteAccounts().includes(id);
	return (
		<Button
			size="icon-sm"
			className="size-6"
			variant="ghost"
			aria-label={
				favorite
					? t("widgets.removefavoriteaccount", { name })
					: t("widgets.addfavoriteaccount", { name })
			}
			aria-pressed={favorite}
			onClick={() => toggleFavoriteAccount(id)}
		>
			<Star
				aria-hidden="true"
				className={favorite ? "fill-current" : undefined}
			/>
		</Button>
	);
}
