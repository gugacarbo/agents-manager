import { expect, test } from "vitest";
import { hasTsSibling, namingViolation } from "./check-naming-conventions";

test.each([
	["src/components/widgets/AccountPlanBadge.tsx", false],
	["src/components/widgets/AccountPlanBadge.stories.tsx", false],
	["src/features/platon-accounts/use-platon-accounts.test.tsx", true],
	["src/lib/hooks/quota-display.test.ts", false],
	["src/features/library/index.ts", false],
	["src/features/library/SomeTypes.d.ts", false],
	["src/components/ui/vendor_dir/anything.tsx", false],
	["src/components/ui", false],
	["src/main.tsx", false],
	["src/router.tsx", false],
])("accepts %s", (relPath, hasTsSiblingFlag) => {
	expect(namingViolation(relPath, hasTsSiblingFlag)).toBeUndefined();
});

test.each([
	"src/components/patterns",
	"src/components/shell",
	"src/components/widgets",
])("accepts directory %s", (relPath) => {
	expect(namingViolation(relPath, false, true)).toBeUndefined();
});

test.each([
	["src/components/widgets/account-plan-badge.tsx", false, false],
	["src/components/Loose.tsx", false, false],
	["src/features/library/LibraryUtils.stories.tsx", true, false],
	["src/features/library/libraryUtils.ts", false, false],
	["src/components/BadDir", false, true],
	["src/components/blocks", false, true],
	["src/components/shell/nested", false, true],
	["src/lib/BadDir/index.ts", false, false],
])("rejects %s", (relPath, hasTsSiblingFlag, isDirectory) => {
	expect(namingViolation(relPath, hasTsSiblingFlag, isDirectory)).toContain(
		relPath,
	);
});

test.each([
	[new Set(["use-x.ts", "use-x.test.tsx"]), "use-x.test.tsx", true],
	[new Set(["use-x.tsx", "use-x.test.tsx"]), "use-x.test.tsx", false],
	[new Set(["use-x.ts"]), "UseX.tsx", false],
	[new Set(["use-x.ts"]), "index.ts", false],
	[new Set(["index.ts"]), "index.tsx", true],
])("hasTsSibling(%j, %s) -> %s", (fileNames, fileName, expected) => {
	expect(hasTsSibling(fileNames, fileName)).toBe(expected);
});
