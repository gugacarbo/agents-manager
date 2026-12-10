import { Loader2Icon } from "lucide-react";
import { cn } from "@/lib/utils/utils";

function Spinner({
	className,
	"aria-hidden": ariaHidden,
	...props
}: React.ComponentProps<"svg">) {
	const decorative = ariaHidden === true || ariaHidden === "true";
	return (
		<Loader2Icon
			role={decorative ? undefined : "status"}
			aria-label={decorative ? undefined : "Loading"}
			aria-hidden={ariaHidden}
			className={cn("size-4 animate-spin", className)}
			{...props}
		/>
	);
}

export { Spinner };
