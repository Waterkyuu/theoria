import { batch, effect, Scroll, signal, Text, View } from "nsh";
import { Benchmarks } from "theoria-native";
import { Action, Caption, Header, Heading } from "../../components/ui/controls";
import { go, refresh, showRun } from "../../stores/desktop";
import { report } from "../../utils/error";
import { tr } from "../../utils/i18n";
import { useOperation } from "../../hooks/use-benchmark";
import { AGENTS } from "../../constants/agents";
import { type Kind, type Status } from "../../types/work";
import { TrialFiles } from "./components/trial-files";

type TrialDetail = {
	/**
	 * Task sent to the agent.
	 */
	prompt: string;
	/**
	 * Final answer if the agent finished.
	 */
	response: string | null;
	/**
	 * Measurements reported by this agent.
	 */
	metrics: {
		/**
		 * Total elapsed milliseconds.
		 */
		durationMs: number;
		/**
		 * Total reported token count.
		 */
		tokens: number | null;
		/**
		 * Number of tool invocations.
		 */
		toolCalls: number;
	} | null;
	/**
	 * Evaluation results available after scoring.
	 */
	report: {
		/**
		 * Automatic checks in case order.
		 */
		checks: {
			/**
			 * Check discriminant.
			 */
			kind: string;
			/**
			 * Individual check verdict.
			 */
			passed: boolean;
			/**
			 * Safe diagnostic identifier.
			 */
			message: string;
		}[];
	} | null;
};
type Trial = {
	/**
	 * Execution cell identifier.
	 */
	id: string;
	/**
	 * Experiment column.
	 */
	agentId: string;
	/**
	 * Captured case name.
	 */
	case: string;
	/**
	 * One-based repetition.
	 */
	attempt: number;
	/**
	 * Execution lifecycle.
	 */
	phase: string;
	/**
	 * Verdict or latest termination reason.
	 */
	status: string;
	/**
	 * Only the inspected cell carries full content.
	 */
	detail: TrialDetail | null;
};
type Run = {
	/**
	 * Persisted benchmark task.
	 */
	id: string;
	/**
	 * Captured benchmark name.
	 */
	name: string;
	/**
	 * Published version under evaluation.
	 */
	versionNumber: number;
	/**
	 * Aggregate status.
	 */
	status: Status;
	/**
	 * Why the run ended early.
	 */
	completionReason: string | null;
	/**
	 * Cancellation is awaiting acknowledgement.
	 */
	cancelRequested: boolean;
	/**
	 * Frozen workspace permission.
	 */
	fileAccess: string;
	/**
	 * Frozen process permission.
	 */
	commandExecution: string;
	/**
	 * Selected cases.
	 */
	caseCount: number;
	/**
	 * Total cells across all pages.
	 */
	trialCount: number;
	/**
	 * Current page of execution cells.
	 */
	trials: Trial[];
	/**
	 * A summary for each selected product profile.
	 */
	agents: {
		/**
		 * Profile column identifier.
		 */
		id: string;
		/**
		 * Local agent product.
		 */
		kind: Kind;
		/**
		 * User-requested model or the local default.
		 */
		model: string | null;
		/**
		 * Passing cells.
		 */
		passed: number;
		/**
		 * Completed cells.
		 */
		finished: number;
		/**
		 * Scheduled cells.
		 */
		total: number;
	}[];
};
/**
 * Waiting tasks remain active while permission decisions are pending.
 */
const active = (run: Run) =>
	["preparing", "running", "waiting"].includes(run.status);

/**
 * Fetch a single page every two seconds while active. Cancel the timer and
 * discard superseded reads on navigation, page changes or trial selection.
 */
const BenchmarkDetail = (props: {
	/**
	 * Selected evaluation task.
	 */
	id: string;
}) => {
	const run = signal<Run>(),
		page = signal(0),
		inspect = signal<string | null>(null);
	const reload = signal(0),
		restore = signal(false);
	const action = useOperation();
	const refreshPage = () => reload.update((n) => n + 1);
	const move = (offset: number) =>
		batch(() => {
			inspect.set(null);
			page.update((n) => n + offset);
		});

	effect(() => {
		reload();
		const id = props.id,
			index = page(),
			selected = inspect();
		let current = true,
			timer: number | undefined;
		const poll = async () => {
			try {
				const next = (await Benchmarks.results(id, index, selected)) as Run;
				if (!current) return;
				const previous = run();
				run.set(next);
				if (active(next)) timer = setTimeout(poll, 2000);
				else if (previous && active(previous)) refresh();
			} catch (error) {
				if (current) report(error);
			}
		};
		poll();
		return () => {
			current = false;
			clearTimeout(timer);
		};
	});
	return (
		<View class="flex-1">
			<Header
				title={tr("Benchmark results", "评测结果")}
				trailing={
					<View class="flex-row items-center gap-2">
						<Action
							label="Benchmarks"
							onPress={() => go({ name: "benchmarks" })}
						/>
						<Action label={tr("Refresh", "刷新")} onPress={refreshPage} />
					</View>
				}
			/>
			<Scroll class="flex-1">
				<View class="gap-4 px-10 py-[30px]">
					<If
						when={run()}
						else={
							<Caption
								text={tr("Waiting for benchmark results…", "正在等待评测结果…")}
							/>
						}
					>
						{(data) => (
							<View class="gap-4">
								<View class="flex-row flex-wrap items-center gap-2">
									<View class="flex-1">
										<Heading title={data().name} />
									</View>
									<If
										when={active(data())}
										else={
											<View class="flex-row gap-2">
												{data().completionReason === "interrupted" && (
													<Action
														label={tr("Resume", "继续未完成的试验")}
														disabled={action.busy()}
														onPress={() =>
															action.run(
																() => Benchmarks.resume(props.id),
																(id) => {
																	if (id === props.id) refreshPage();
																	showRun(id);
																},
															)
														}
													/>
												)}
												<Action
													primary
													disabled={action.busy()}
													label={
														restore()
															? tr(
																	"Restore mount and rerun",
																	"恢复挂载并重新运行",
																)
															: tr("Rerun", "重新运行")
													}
													onPress={() =>
														action.run(
															() => Benchmarks.rerun(props.id, restore()),
															(id) => (id ? showRun(id) : restore.set(true)),
														)
													}
												/>
											</View>
										}
									>
										<Action
											disabled={action.busy() || data().cancelRequested}
											label={tr("Stop run", "取消运行")}
											onPress={() =>
												action.run(
													() => Benchmarks.cancel(props.id),
													() => {
														refresh();
														refreshPage();
													},
												)
											}
										/>
									</If>
								</View>
								<Caption
									text={
										"v" +
										data().versionNumber +
										" · " +
										data().status +
										" · " +
										data().caseCount +
										tr(" cases · ", " 个用例 · ") +
										data().trialCount +
										tr(" trials · ", " 次试验 · ") +
										data().fileAccess +
										" · " +
										data().commandExecution
									}
								/>
								{data().agents.map((agent) => (
									<View class="p-3 bg-muted rounded-lg">
										<Text class="text-sm text-foreground">
											{AGENTS[agent.kind].name +
												" · " +
												(agent.model ?? tr("Default model", "默认模型")) +
												" · " +
												agent.passed +
												tr(" passed · ", " 次通过 · ") +
												agent.finished +
												"/" +
												agent.total +
												tr(" finished", " 已完成")}
										</Text>
									</View>
								))}
								<Each of={data().trials} key={(trial) => trial.id}>
									{(trial) => (
										<View class="gap-2">
											<View class="flex-row items-center gap-2">
												<Text class="flex-1 text-sm text-foreground">
													{trial().case}
												</Text>
												<Caption
													text={
														AGENTS[
															data().agents.find(
																(agent) => agent.id === trial().agentId,
															)!.kind
														].name +
														" · #" +
														trial().attempt +
														" · " +
														trial().status
													}
												/>
												<Action
													label={
														inspect() === trial().id
															? tr("Close", "关闭")
															: tr("Inspect", "查看")
													}
													onPress={() =>
														inspect.set(
															inspect() === trial().id ? null : trial().id,
														)
													}
												/>
											</View>
											<If
												when={trial().id === inspect() ? trial().detail : null}
											>
												{(info) => (
													<View class="p-3 gap-2 border border-border rounded-lg">
														<Caption text={info().prompt} />
														<If when={info().metrics}>
															{(m) => (
																<Caption
																	text={
																		m().durationMs +
																		" ms · Tokens " +
																		(m().tokens ?? "—") +
																		" · " +
																		m().toolCalls +
																		tr(" tool calls", " 次工具调用")
																	}
																/>
															)}
														</If>
														{info().response && (
															<Text class="text-sm text-foreground">
																{info().response}
															</Text>
														)}
														{info().report?.checks.map((c) => (
															<Caption
																text={
																	c.kind +
																	" · " +
																	(c.passed
																		? tr("Passed", "通过")
																		: tr("Failed", "失败")) +
																	" · " +
																	c.message
																}
															/>
														))}
														{trial().phase === "finished" && (
															<TrialFiles task={props.id} trial={trial().id} />
														)}
													</View>
												)}
											</If>
										</View>
									)}
								</Each>
								<View class="flex-row gap-2">
									{page() > 0 && (
										<Action
											label={tr("Previous", "上一页")}
											onPress={() => move(-1)}
										/>
									)}
									{(page() + 1) * 20 < data().trialCount && (
										<Action
											label={tr("Next", "下一页")}
											onPress={() => move(1)}
										/>
									)}
								</View>
							</View>
						)}
					</If>
				</View>
			</Scroll>
		</View>
	);
};

export { BenchmarkDetail };
