import { computed, Scroll, signal, Text, View, windowSize } from "nsh";
import { Button, DataTable, TextView } from "nsh/base";
import { Icon } from "nsh-icon";
import {
	ChevronDown,
	ChevronRight,
	Maximize2,
	Minimize2,
	Square,
} from "nsh-icon-lucide";
import { Work } from "theoria-native";
import { Caption } from "~/components/ui/controls";
import { refresh } from "~/stores/desktop";
import { report } from "~/utils/error";
import { t } from "nsh/i18n";
import { AGENTS } from "~/constants/agents";
import { type Agent, type Status, type Task } from "~/types/work";

type TranscriptProps = {
	/** Session shown in this independent panel. */
	agent: Agent;
};

type SummaryProps = Pick<Task, "agents"> & {
	/** Whether the transcript panel is hidden. */
	expanded: boolean;
	/** Switch between full and split views. */
	resize: () => void;
	/** Return to transcripts alone. */
	close: () => void;
};

/**
 * Match lifecycle labels to the current locale without changing the saved status.
 *
 * @example
 * lifecycle("waiting")
 */
const lifecycle = (status: Status) =>
	({
		preparing: [
			t("transcript.preparing"),
			t("transcript.preparingFolder"),
			"bg-muted-foreground",
		],
		running: [
			t("activity.running"),
			t("transcript.generating"),
			"bg-secondary-foreground",
		],
		waiting: [t("activity.waiting"), t("transcript.waiting"), "bg-warning"],
		completed: [t("transcript.completed"), t("transcript.saved"), "bg-success"],
		failed: [t("results.failed"), t("transcript.failed"), "bg-destructive"],
		stopped: [
			t("transcript.stopped"),
			t("transcript.stoppedHint"),
			"bg-muted-foreground",
		],
	})[status];

/**
 * Preserve missing latency as distinct from a measured zero.
 *
 * @example
 * seconds(1250)
 */
const seconds = (ms?: number | null) =>
	ms == null ? null : t("units.seconds", { count: (ms / 1000).toFixed(2) });

/**
 * Render one independent agent session, including persisted follow-up turns.
 *
 * @example
 * <Transcript agent={agent()} />
 */
const Transcript = (props: TranscriptProps) => {
	const agent = () => props.agent;
	const product = computed(() => AGENTS[agent().kind]);
	const state = computed(() => lifecycle(agent().status));
	const stopping = signal(false);
	/**
	 * Keep sibling sessions active when stopping this panel.
	 */
	const stop = async () => {
		if (stopping()) return;
		stopping.set(true);
		try {
			await Work.stopAgent(agent().id);
			refresh();
		} catch (error) {
			report(error);
		} finally {
			stopping.set(false);
		}
	};
	return (
		<View class="min-w-0 flex-1 overflow-hidden rounded-xl border border-border">
			<View class="h-16 flex-row items-center gap-2 border-b border-border px-4">
				<Icon icon={product().icon} size={24} class="text-foreground" />
				<Text
					class="flex-1 text-xs text-muted-foreground"
					style={{ numberOfLines: 1 }}
				>
					{[agent().model ?? product().name, agent().mode]
						.filter(Boolean)
						.join(" ")}
				</Text>
				<View class={"size-2 rounded-full " + state()[2]} />
				<Text class="text-xs text-foreground">{state()[0]}</Text>
			</View>
			<Scroll class="h-[388px]">
				<View class="min-h-[388px] gap-4 p-4">
					<Each of={agent().turns} key="index">
						{(turn) => (
							<View class="gap-3">
								<View class="gap-1 rounded-lg bg-muted p-3">
									<Text class="text-[11px] text-muted-foreground">
										{t("transcript.you")}
									</Text>
									<Text class="text-sm text-foreground">{turn().prompt}</Text>
								</View>
								<Each of={turn().metrics?.toolCalls} key="index">
									{(tool) => (
										<View class="flex-row items-center justify-between gap-2">
											<Text class="flex-1 text-xs text-foreground">
												{tool().name}
											</Text>
											<Text class="text-xs text-muted-foreground">
												{tool().status +
													" · " +
													t("units.milliseconds", { count: tool().durationMs })}
											</Text>
										</View>
									)}
								</Each>
								<Text class="text-[11px] text-muted-foreground">
									{t("transcript.response")}
								</Text>
								<TextView
									selectable
									markdown={turn().response ?? state()[1]}
									options={{ images: false, links: false, html: false }}
									class="text-sm leading-5 text-foreground"
								/>
							</View>
						)}
					</Each>
					<View class="flex-1" />
					<View class="h-12 flex-row items-center gap-2 rounded-lg bg-muted px-3">
						<View class={"size-2 rounded-full " + state()[2]} />
						<Text class="flex-1 text-[13px] text-foreground">{state()[1]}</Text>
					</View>
				</View>
			</Scroll>
			<View class="h-12 flex-row items-center justify-between bg-muted px-4">
				<Text class="text-xs text-muted-foreground">
					{(seconds(agent().metrics?.totalDurationMs) ?? "-") +
						" · " +
						(agent().metrics?.tokenUsage?.totalTokens ?? "-") +
						" tokens"}
				</Text>
				<If when={agent().status === "running" || agent().status === "waiting"}>
					<Button
						class="rounded-md p-2 hover:bg-background active:opacity-70"
						onPress={stop}
						disabled={stopping()}
						accessibilityLabel={t("transcript.stop") + " " + product().name}
					>
						<Icon icon={Square} size={16} class="text-foreground" />
					</Button>
				</If>
			</View>
		</View>
	);
};

/**
 * Compare saved metrics by agent with optional usage and tool breakdowns.
 *
 * @example
 * <Summary agents={agents()} expanded={false} resize={expand} close={close} />
 */
const Summary = (props: SummaryProps) => {
	const tokens = signal(false);
	const tools = signal(false);
	const tokenTitle = () => t("comparison.totalTokens");
	const toolTitle = () => t("comparison.tools");
	const rows = computed(() => {
		const row = (
			title: string,
			value: (a: Agent) => number | string | null | undefined,
		) => [
			title,
			...props.agents.map((a) => String(value(a) ?? t("agents.unavailable"))),
		];
		const data = [
			row(t("comparison.status"), (a) => lifecycle(a.status)[0]),
			row(t("comparison.duration"), (a) => seconds(a.metrics?.totalDurationMs)),
			row(t("comparison.firstToken"), (a) =>
				seconds(a.metrics?.timeToFirstTokenMs),
			),
			row(tokenTitle(), (a) => a.metrics?.tokenUsage?.totalTokens),
		];
		if (tokens()) {
			data.push(
				row(t("comparison.input"), (a) => a.metrics?.tokenUsage?.inputTokens),
				row(t("comparison.output"), (a) => a.metrics?.tokenUsage?.outputTokens),
				row(
					t("comparison.cached"),
					(a) => a.metrics?.tokenUsage?.cachedInputTokens,
				),
			);
		}
		data.push(row(toolTitle(), (a) => a.metrics?.toolCallCount));
		if (tools()) {
			const count = Math.max(
				0,
				...props.agents.map((a) => a.metrics?.toolCalls?.length ?? 0),
			);
			for (let i = 0; i < count; i++) {
				data.push(
					row(t("comparison.call", { number: i + 1 }), (a) => {
						const tool = a.metrics?.toolCalls?.[i];
						return (
							tool &&
							[tool.name, tool.status, seconds(tool.durationMs)].join(" · ")
						);
					}),
				);
			}
		}
		data.push(
			row(t("comparison.changes"), (a) => {
				const files = a.metrics?.files;
				return (
					files &&
					[
						t("comparison.added"),
						files.added,
						t("comparison.modified"),
						files.modified,
						t("comparison.deleted"),
						files.deleted,
					].join(" ")
				);
			}),
		);
		return data;
	});
	const metric = (title: string) => {
		const expanded =
			title === tokenTitle() ? tokens : title === toolTitle() ? tools : null;
		if (!expanded) return <Text class="text-xs text-foreground">{title}</Text>;
		return (
			<Button
				class="flex-row items-center gap-1 py-2 hover:bg-muted"
				onPress={() => expanded.update((v) => !v)}
			>
				<Icon
					icon={expanded() ? ChevronDown : ChevronRight}
					size={12}
					class="text-muted-foreground"
				/>
				<Text class="text-xs text-foreground">{title}</Text>
			</Button>
		);
	};
	return (
		<View class="flex-1 bg-background">
			<View class="flex-row items-center gap-2 border-b border-border p-4">
				<View class="flex-1 gap-1">
					<Text class="text-sm font-semibold text-foreground">
						{t("comparison.title")}
					</Text>
					<Caption text={t("comparison.readOnly")} />
				</View>
				<If when={windowSize().width >= 768}>
					<Button
						class="rounded-md p-2 hover:bg-muted"
						onPress={props.resize}
						accessibilityLabel={
							props.expanded ? t("comparison.restore") : t("comparison.expand")
						}
					>
						<Icon
							icon={props.expanded ? Minimize2 : Maximize2}
							size={16}
							class="text-foreground"
						/>
					</Button>
				</If>
				<Button class="rounded-md p-2 hover:bg-muted" onPress={props.close}>
					<Text class="text-sm text-foreground">{t("common.close")}</Text>
				</Button>
			</View>
			<DataTable
				class="flex-1"
				fontSize={12}
				headerHeight={40}
				rowHeight={44}
				accessibilityLabel={t("comparison.title")}
				classes={{
					header: "bg-muted",
					headerCell: "px-3 text-xs text-foreground",
					cell: "px-3 text-xs text-foreground",
					row: "border-b border-border",
					rowHover: "bg-muted",
				}}
				columns={[
					{
						key: "metric",
						title: t("comparison.metric"),
						fixed: true,
						width: 140,
						renderCell: (cell) => metric(cell.text),
					},
					...props.agents.map((agent) => ({
						key: agent.id,
						title: AGENTS[agent.kind].name,
						width: 235,
						grow: 1,
					})),
				]}
				data={rows()}
			/>
		</View>
	);
};

export { Summary, Transcript };
