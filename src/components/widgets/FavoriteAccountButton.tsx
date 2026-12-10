import { Star } from "lucide-react";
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
	const favorite = useFavoriteAccounts().includes(id);
	return (
		<Button
			size="icon-sm"
			className="size-6"
			variant="ghost"
			aria-label={`${favorite ? "Remove" : "Add"} ${name} ${favorite ? "from" : "to"} favorites`}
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
