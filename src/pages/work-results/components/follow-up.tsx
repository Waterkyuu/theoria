import { computed, signal, Text, View } from "nsh";
import { Button, Input, Popover } from "nsh/base";
import { Icon } from "nsh-icon";
import { ChevronDown } from "nsh-icon-lucide";
import { Work } from "theoria-native";
import { Caption } from "../../../components/ui/controls";
import { refresh } from "../../../stores/desktop";
import { report } from "../../../utils/error";
import { tr } from "../../../utils/i18n";
import { Send } from "../../../components/work-controls";
import { AGENTS } from "../../../constants/agents";
import { type Agent, type Task } from "../../../types/work";

/**
 * Offer only sessions the execution service can resume. An empty recipient list
 * is the explicit broadcast choice, never a fallback for a missing recipient.
 *
 * @example
 * <FollowUp id={id} agents={targets()} />
 */
const FollowUp = (
	props: {
		/**
		 * Task receiving the follow-up message.
		 */
		id: string;
	} & Pick<Task, "agents">,
) => {
	const draft = signal("");
	const open = signal(false);
	const target = signal<Agent | null>(null);
	const sending = signal(false);
	const disabled = computed(() => sending() || !draft().trim());
	const all = () => tr("All Agents", "全部 Agent");
	/**
	 * Null is the deliberate broadcast option in the recipient menu.
	 *
	 * @example
	 * select(null)
	 */
	const select = (agent: Agent | null) => {
		target.set(agent);
		open.set(false);
	};
	/**
	 * Keep the current draft available if the native service rejects the turn.
	 */
	const send = async () => {
		if (disabled()) return;
		const recipient = target();
		sending.set(true);
		try {
			const turn = Work.followUp(
				props.id,
				draft().trim(),
				recipient ? [recipient.id] : [],
			);
			refresh();
			await turn;
			draft.set("");
		} catch (error) {
			report(error);
		} finally {
			sending.set(false);
			refresh();
		}
	};
	return (
		<View class="absolute bottom-6 left-6 right-6">
			<View class="w-full max-w-[720px] self-center rounded-2xl border border-input bg-card shadow-md">
				<View class="flex-row border-b border-border p-2">
					<Popover
						open={open()}
						placement="top"
						align="start"
						offset={8}
						onOpenChange={({ open: value }) => open.set(value)}
						trigger={
							<Button class="h-7 flex-row items-center gap-2 rounded-md px-2 hover:bg-muted">
								<Text class="text-xs text-foreground">
									{target() ? AGENTS[target()!.kind].name : all()}
								</Text>
								<Each of={props.agents.slice(0, 3)} key={(agent) => agent.id}>
									{(agent) => (
										<Icon
											icon={AGENTS[agent().kind].icon}
											size={16}
											class="text-foreground"
										/>
									)}
								</Each>
								<Icon
									icon={ChevronDown}
									size={12}
									class="text-muted-foreground"
								/>
							</Button>
						}
					>
						<View class="w-72 gap-1 rounded-lg border border-border bg-background p-2 shadow-lg">
							<Button
								class="rounded-md p-2 hover:bg-muted"
								onPress={() => select(null)}
							>
								<Text class="text-sm text-foreground">{all()}</Text>
							</Button>
							<Each of={props.agents} key={(agent) => agent.id}>
								{(agent) => (
									<Button
										class="flex-row items-center gap-2 rounded-md p-2 hover:bg-muted"
										onPress={() => select(agent())}
									>
										<Icon
											icon={AGENTS[agent().kind].icon}
											size={16}
											class="text-foreground"
										/>
										<Text class="text-sm text-foreground">
											{AGENTS[agent().kind].name}
										</Text>
										<Caption
											text={agent().model ?? tr("Unknown model", "未知模型")}
										/>
									</Button>
								)}
							</Each>
						</View>
					</Popover>
				</View>
				<View class="flex-row items-center gap-2 px-4 py-3">
					<Input
						class="h-10 flex-1 text-sm text-foreground"
						value={draft()}
						multiline
						submitBehavior="submit"
						onChange={({ value }) => draft.set(value)}
						onSubmit={send}
						placeholder={tr(
							"Send another message to the existing Agents…",
							"继续向现有 Agent 发送消息…",
						)}
					/>
					<Send
						label={tr("Send follow-up", "发送继续任务")}
						disabled={disabled()}
						send={send}
					/>
				</View>
			</View>
		</View>
	);
};

export { FollowUp };
