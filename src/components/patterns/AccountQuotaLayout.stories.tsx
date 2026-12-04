import type { Meta, StoryObj } from "@storybook/react-vite";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { AccountQuotaHeader, AccountQuotaRow } from "./AccountQuotaLayout";

const meta: Meta<typeof AccountQuotaHeader> = {
	title: "Patterns/AccountQuotaLayout",
	component: AccountQuotaHeader,
	decorators: [
		(Story) => (
			<Card className="mx-auto w-full max-w-3xl">
				<Story />
			</Card>
		),
	],
};

export default meta;
type Story = StoryObj<typeof AccountQuotaHeader>;

export const Default: Story = {
	args: {
		identity: <p className="text-sm font-medium">Personal account</p>,
		quotas: (
			<div className="space-y-2">
				<AccountQuotaRow
					label="5-hour quota"
					shortLabel="5h"
					percent={30}
					meaning="used"
					reset="in 2h"
				/>
				<AccountQuotaRow
					label="Weekly quota"
					shortLabel="Week"
					percent={null}
					meaning="used"
					reset={null}
				/>
			</div>
		),
		actions: (
			<Button variant="outline" size="sm">
				Refresh quotas
			</Button>
		),
	},
};
