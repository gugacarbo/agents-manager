import { Chunk } from "@codemirror/merge";
import { Text } from "@codemirror/state";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { PageShell, SplitWorkspace } from "@/components/patterns";
import { Empty, EmptyDescription, EmptyHeader } from "@/components/ui/empty";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { CodeEditor } from "@/components/widgets/CodeEditor";
import { detectSecretSpans, maskedConfig } from "@/lib/utils/editor-secrets";
import { cn } from "@/lib/utils/utils";

const INITIAL_ORIGINAL = `{
  "mcpServers": {
    "filesystem": {
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-filesystem", "/workspace"]
    }
  }
}`;

const INITIAL_DRAFT = `{
  "mcpServers": {
    "filesystem": {
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-filesystem", "/home/demo"]
    }
  }
}`;

const originalDoc = Text.of(INITIAL_ORIGINAL.split("\n"));

function changedLines(doc: Text, from: number, end: number, sign: string) {
	return doc
		.sliceString(from, end)
		.split("\n")
		.map((line) => `${sign} ${line}`)
		.join("\n");
}

function SampleDiff({
	draft,
	className,
}: {
	draft: string;
	className?: string;
}) {
	const { t } = useTranslation();
	// Mask anything that looks like a secret before it reaches the diff.
	const masked = maskedConfig(draft, detectSecretSpans(draft));
	const edited = Text.of(masked.split("\n"));
	const chunks = Chunk.build(originalDoc, edited, {
		scanLimit: 500,
		timeout: 30,
	});
	return (
		<section
			aria-label={t("diff.changesfromoriginal")}
			className={cn(
				"demo-editor-height rounded-lg border border-border bg-card",
				className,
			)}
		>
			<ScrollArea className="h-full p-3">
				{chunks.length === 0 ? (
					<Empty className="items-start border-none p-0 text-left md:p-0">
						<EmptyHeader className="items-start text-left">
							<EmptyDescription>
								{t("diff.nochangesfromtheoriginal")}
							</EmptyDescription>
						</EmptyHeader>
					</Empty>
				) : (
					<div className="space-y-3 font-mono text-sm">
						{chunks.map((chunk) => (
							<div key={`${chunk.fromA}:${chunk.fromB}`}>
								{chunk.fromA !== chunk.toA && (
									<pre className="diff-removed whitespace-pre-wrap wrap-anywhere px-2 py-1">
										{changedLines(originalDoc, chunk.fromA, chunk.endA, "-")}
									</pre>
								)}
								{chunk.fromB !== chunk.toB && (
									<pre className="diff-added whitespace-pre-wrap wrap-anywhere px-2 py-1">
										{changedLines(edited, chunk.fromB, chunk.endB, "+")}
									</pre>
								)}
							</div>
						))}
					</div>
				)}
			</ScrollArea>
		</section>
	);
}

function useIsWideViewport(): boolean {
	const [isWide, setIsWide] = useState(() => {
		if (typeof window === "undefined") {
			return true;
		}
		return window.innerWidth >= 1024;
	});

	useEffect(() => {
		function handleResize() {
			setIsWide(window.innerWidth >= 1024);
		}
		window.addEventListener("resize", handleResize);
		return () => window.removeEventListener("resize", handleResize);
	}, []);

	return isWide;
}

export function DiffDemoPage() {
	const { t } = useTranslation();
	// Read-only sample: nothing typed here can leak, and detectable
	// secrets are masked in both the editor spans and the diff.
	const draft = INITIAL_DRAFT;
	const [activeTab, setActiveTab] = useState<"editor" | "diff">("editor");
	const isWide = useIsWideViewport();
	const secretSpans = detectSecretSpans(draft);

	return (
		<PageShell
			title={t("diff.diffdemo")}
			description={t("diff.samplejsononly")}
			width="wide"
		>
			{isWide ? (
				<SplitWorkspace
					defaultPrimarySize={50}
					minPrimarySize={25}
					maxPrimarySize={75}
					primary={
						<div className="flex h-full min-w-0 flex-col">
							<h3 className="border-b border-border px-4 py-2.5 text-sm font-medium">
								{t("diff.sampleeditor")}
							</h3>
							<CodeEditor
								value={draft}
								readOnly
								secretSpans={secretSpans}
								revealSecrets={false}
								ariaLabel={t("diff.sampleeditor")}
								className="demo-editor-height rounded-none border-0"
							/>
						</div>
					}
					secondary={
						<div className="flex h-full min-w-0 flex-col">
							<h3 className="border-b border-border px-4 py-2.5 text-sm font-medium">
								{t("diff.changesfromoriginal")}
							</h3>
							<SampleDiff draft={draft} className="rounded-none border-0" />
						</div>
					}
				/>
			) : (
				<Tabs
					value={activeTab}
					onValueChange={(value) => {
						if (value === "editor" || value === "diff") {
							setActiveTab(value);
						}
					}}
				>
					<TabsList aria-label={t("diff.diffdemoviews")}>
						<TabsTrigger id="demo-tab-editor" value="editor">
							{t("diff.sampleeditor")}
						</TabsTrigger>
						<TabsTrigger id="demo-tab-diff" value="diff">
							{t("diff.changesfromoriginal")}
						</TabsTrigger>
					</TabsList>
					<TabsContent
						id="demo-panel-editor"
						value="editor"
						forceMount
						className={activeTab === "editor" ? "min-w-0" : "hidden"}
					>
						<CodeEditor
							value={draft}
							readOnly
							secretSpans={secretSpans}
							revealSecrets={false}
							ariaLabel={t("diff.sampleeditor")}
							className="demo-editor-height"
						/>
					</TabsContent>
					<TabsContent id="demo-panel-diff" value="diff" className="min-w-0">
						<SampleDiff draft={draft} />
					</TabsContent>
				</Tabs>
			)}
		</PageShell>
	);
}
