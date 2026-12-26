import { useQuery } from "~/hooks/use-query";
import { taskDetail } from "~/queries/task";
import { computed, Scroll, signal, Text, View, windowSize } from "nsh";
import { Button, ResizablePanel, ResizablePanelGroup } from "nsh/base";
import { Icon } from "nsh-icon";
import { Columns3 } from "nsh-icon-lucide";
import { Header } from "../../components/ui/controls";
import { tr } from "../../utils/i18n";
import { Environment } from "../../components/work-controls";
import { useAgentMenu } from "../../hooks/use-agent-menu";
import { type Agent } from "../../types/work";
import { Summary, Transcript } from "./components/task-comparison";
import { FollowUp } from "./components/follow-up";

type DetailProps = {
	/** Persisted task identifier selected by the sidebar. */
	id: string;
};

/**
 * Keep the comparison layout local while the selected task updates in the cache.
 *
 * @example
 * <WorkDetail id={id} />
 */
const WorkDetail = (props: DetailProps) => {
	const detail = useQuery(() => taskDetail(props.id));
	const summary = signal(false);
	const full = signal(false);
	const width = signal<number | null>(null);
	const expanded = computed(
		() => summary() && (full() || windowSize().width < 768),
	);
	const picker = useAgentMenu();
	const agents = computed(() => detail().data?.agents ?? []);
	const rows = computed(() => {
		const count = agents().length;
		const w = windowSize().width;
		const three = (count === 3 && w >= 1280) || (count >= 5 && w >= 1536);
		const two = (count === 2 && w >= 1280) || (count >= 4 && w >= 1024);
		const columns = three ? 3 : two ? 2 : 1;
		const chunks: Agent[][] = [];
		for (let i = 0; i < count; i += columns)
			chunks.push(agents().slice(i, i + columns));
		return chunks;
	});
	const targets = computed(() => {
		const status = detail().data?.status;
		if (status !== "completed" && status !== "waiting" && status !== "failed")
			return [];
		return agents().filter(
			(a) =>
				a.resumable && (a.status === "completed" || a.status === "waiting"),
		);
	});
	/**
	 * Always reopen the comparison in the default split view.
	 */
	const close = () => {
		summary.set(false);
		full.set(false);
	};
	return (
		<View class="flex-1 bg-background">
			<Header
				title={detail().data?.title ?? tr("Restoring task", "正在恢复任务")}
				trailing={
					<Button
						class="h-7 flex-row items-center gap-1 rounded-md border border-border px-2 hover:bg-muted"
						onPress={() => (summary() ? close() : summary.set(true))}
					>
						<Icon icon={Columns3} size={16} class="text-foreground" />
						<Text class="text-xs text-foreground">
							{tr("View result summary", "查看结果汇总")}
						</Text>
					</Button>
				}
			/>
			<ResizablePanelGroup
				axis="horizontal"
				handleClass="bg-border"
				handleAccessibilityLabel={tr(
					"Resize result summary",
					"调整结果汇总宽度",
				)}
			>
				<ResizablePanel visible={!expanded()} minSize={260}>
					<Scroll class="flex-1">
						<View class="gap-4 p-6 pb-44">
							<Each of={rows()} key="index">
								{(row) => (
									<View class="flex-row gap-4">
										<Each of={row()} key={(agent) => agent.id}>
											{(agent) => <Transcript agent={agent()} />}
										</Each>
									</View>
								)}
							</Each>
						</View>
					</Scroll>
				</ResizablePanel>
				<ResizablePanel
					visible={summary()}
					minSize={360}
					size={expanded() ? undefined : (width() ?? windowSize().width * 0.4)}
					onResize={({ size }) => {
						if (!expanded()) width.set(size);
					}}
				>
					<If when={summary()}>
						<Summary
							agents={agents()}
							expanded={expanded()}
							resize={() => full.update((v) => !v)}
							close={close}
						/>
					</If>
				</ResizablePanel>
			</ResizablePanelGroup>
			<If when={!expanded() && targets().length > 0}>
				<FollowUp id={props.id} agents={targets()} />
			</If>
			<Environment picker={picker} />
		</View>
	);
};

export { WorkDetail };
