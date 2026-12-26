import { batch, effect, Scroll, signal, Text, View } from "nsh";
import { Pagination, TextView } from "nsh/base";
import { Benchmarks } from "theoria-native";
import { Action, Caption, Header, Heading } from "~/components/ui/controls";
import { go, refresh, showRun } from "~/stores/desktop";
import { report } from "~/utils/error";
import { t } from "nsh/i18n";
import { useOperation } from "~/hooks/use-benchmark";
import { AGENTS } from "~/constants/agents";
import { type Kind, type Status } from "~/types/work";
import { TrialFiles } from "./components/trial-files";

type TrialDetail = {
	/** Task sent to the agent. */
	prompt: string;
	/** Final answer if the agent finished. */
	response: string | null;
	/** Measurements reported by this agent. */
	metrics: {
		/** Total elapsed milliseconds. */
		durationMs: number;
		/** Total reported token count. */
		tokens: number | null;
		/** Number of tool invocations. */
		toolCalls: number;
	} | null;
	/** Evaluation results available after scoring. */
	report: {
		/** Automatic checks in case order. */
		checks: {
			/** Check discriminant. */
			kind: string;
			/** Individual check verdict. */
			passed: boolean;
			/** Safe diagnostic identifier. */
			message: string;
		}[];
	} | null;
};
type Trial = {
	/** Execution cell identifier. */
	id: string;
	/** Experiment column. */
	agentId: string;
	/** Captured case name. */
	case: string;
	/** One-based repetition. */
	attempt: number;
	/** Execution lifecycle. */
	phase: string;
	/** Verdict or latest termination reason. */
	status:
		| "queued"
		| "preparing"
		| "running"
		| "waiting"
		| "waiting_permission"
		| "collecting"
		| "evaluating"
		| "stopping"
		| "finished"
		| "completed"
		| "failed"
		| "stopped"
		| "passed"
		| "interaction_required"
		| "cancelled"
		| "timed_out"
		| "agent_error"
		| "environment_error"
		| "evaluation_error"
		| "interrupted";
	/** Only the inspected cell carries full content. */
	detail: TrialDetail | null;
};
type Run = {
	/** Persisted benchmark task. */
	id: string;
	/** Captured benchmark name. */
	name: string;
	/** Published version under evaluation. */
	versionNumber: number;
	/** Aggregate status. */
	status: Status;
	/** Why the run ended early. */
	completionReason: string | null;
	/** Cancellation is awaiting acknowledgement. */
	cancelRequested: boolean;
	/** Frozen workspace permission. */
	fileAccess: "read_only" | "allow_edits";
	/** Frozen process permission. */
	commandExecution: "allow" | "ask" | "deny";
	/** Selected cases. */
	caseCount: number;
	/** Total cells across all pages. */
	trialCount: number;
	/** Current page of execution cells. */
	trials: Trial[];
	/** A summary for each selected product profile. */
	agents: {
		/** Profile column identifier. */
		id: string;
		/** Local agent product. */
		kind: Kind;
		/** User-requested model or the local default. */
		model: string | null;
		/** Passing cells. */
		passed: number;
		/** Completed cells. */
		finished: number;
		/** Scheduled cells. */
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
	/** Selected evaluation task. */
	id: string;
}) => {
	const run = signal<Run>(),
		page = signal(0),
		inspect = signal<string | null>(null);
	const reload = signal(0),
		restore = signal(false);
	const action = useOperation();
	const refreshPage = () => reload.update((n) => n + 1);
	/**
	 * Reset trial selection when switching pages. Native pagination starts at one.
	 *
	 * @example
	 * move({ page: 2 })
	 */
	const move = (event: { page: number }) =>
		batch(() => {
			inspect.set(null);
			page.set(event.page - 1);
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
				title={t("results.title")}
				trailing={
					<View class="flex-row items-center gap-2">
						<Action
							label={t("sidebar.benchmarks")}
							onPress={() => go({ name: "benchmarks" })}
						/>
						<Action label={t("results.refresh")} onPress={refreshPage} />
					</View>
				}
			/>
			<Scroll class="flex-1">
				<View class="gap-4 px-10 py-[30px]">
					<If when={run()} else={<Caption text={t("results.waiting")} />}>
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
														label={t("results.resume")}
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
															? t("results.restore")
															: t("results.rerun")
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
											label={t("results.stop")}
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
									text={t("results.summary", {
										version: data().versionNumber,
										status: t(`runState.${data().status}`),
										cases: data().caseCount,
										trials: data().trialCount,
										files:
											data().fileAccess === "allow_edits"
												? t("evaluation.allowEdits")
												: t("compose.readOnly"),
										commands: t(`compose.${data().commandExecution}`),
									})}
								/>
								{data().agents.map((agent) => (
									<View class="p-3 bg-muted rounded-lg">
										<Text class="text-sm text-foreground">
											{AGENTS[agent.kind].name +
												" · " +
												(agent.model ?? t("results.defaultModel")) +
												" · " +
												t("results.progress", {
													passed: agent.passed,
													finished: agent.finished,
													total: agent.total,
												})}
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
														t(`runState.${trial().status}`)
													}
												/>
												<Action
													label={
														inspect() === trial().id
															? t("common.close")
															: t("benchmark.inspect")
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
																	text={t("results.metrics", {
																		duration: m().durationMs,
																		tokens: m().tokens ?? "—",
																		count: m().toolCalls,
																	})}
																/>
															)}
														</If>
														{info().response && (
															<TextView
																class="text-sm text-foreground"
																markdown={info().response ?? ""}
																selectable
																options={{
																	images: false,
																	links: false,
																	html: false,
																}}
															/>
														)}
														{info().report?.checks.map((c) => (
															<Caption
																text={
																	c.kind +
																	" · " +
																	(c.passed
																		? t("results.passed")
																		: t("results.failed")) +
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
								<If when={data().trialCount > 20}>
									<Pagination
										page={page() + 1}
										totalPages={Math.ceil(data().trialCount / 20)}
										accessibilityLabel={t("results.title")}
										previousAccessibilityLabel={t("common.previous")}
										nextAccessibilityLabel={t("common.next")}
										class="gap-2 items-center"
										itemClass="rounded-md border border-border px-3 py-2 text-sm text-foreground hover:bg-muted selected:bg-muted disabled:opacity-40"
										onChange={move}
									/>
								</If>
							</View>
						)}
					</If>
				</View>
			</Scroll>
		</View>
	);
};

export { BenchmarkDetail };
