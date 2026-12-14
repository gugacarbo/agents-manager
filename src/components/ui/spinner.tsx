import { Loader2Icon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { cn } from "@/lib/utils/utils";

function Spinner({
	className,
	"aria-hidden": ariaHidden,
	...props
}: React.ComponentProps<"svg">) {
	const { t } = useTranslation();
	const decorative = ariaHidden === true || ariaHidden === "true";
	return (
		<Loader2Icon
			role={decorative ? undefined : "status"}
			aria-label={decorative ? undefined : t("ui.loading")}
			aria-hidden={ariaHidden}
			className={cn("size-4 animate-spin", className)}
			{...props}
		/>
	);
}

export { Spinner };
