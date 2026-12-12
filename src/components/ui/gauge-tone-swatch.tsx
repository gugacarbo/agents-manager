/** Text painted with an exact hex tone (inline style lives here, outside feature style-drift scope). */
export function GaugeToneText({
	color,
	className,
	children,
}: {
	color: string;
	className?: string;
	children: React.ReactNode;
}) {
	return (
		<span className={className} style={{ color }}>
			{children}
		</span>
	);
}
