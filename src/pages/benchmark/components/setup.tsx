import { effect, signal, Text, untracked, View } from "nsh";
import { Checkbox } from "nsh/base";
import { Icon } from "nsh-icon";
import { Check } from "nsh-icon-lucide";
import { Benchmarks } from "theoria-native";
import {
	Action,
	Caption,
	Field,
	Heading,
} from "../../../components/ui/controls";
import { notify, workspace, showRun } from "../../../stores/desktop";
import { tr } from "../../../utils/i18n";
import { type Mount } from "../../../types/navigation";
import { useOperation } from "../../../hooks/use-benchmark";
import { type Detail } from "../../../types/benchmark";
import { AGENTS } from "../../../constants/agents";
import { type Kind } from "../../../types/work";

type Setup = {
	/**
	 * Docker engine probe.
	 */
	docker: string;
	/**
	 * Pinned Harbor CLI probe.
	 */
	harbor: string;
	/**
	 * Locally cached verifier image probe.
	 */
	verifierImage: string;
	/**
	 * Platform-specific Docker installation page.
	 */
	dockerInstallUrl: string;
};
type Problem = {
	/**
	 * Missing requirement.
	 */
	kind: string;
	/**
	 * Product associated with a failed probe.
	 */
	agent: Kind | null;
	/**
	 * Index of the case missing required files.
	 */
	position: number | null;
};
type Launch =
	| {
			/**
			 * Newly created task.
			 */
			id: string;
	  }
	| {
			/**
			 * Failed preflight checks.
			 */
			issues: Problem[];
	  };

/**
 * Keep dependency installation behind explicit actions.
 */
const Environment = () => {
	const state = signal<Setup>();
	const check = useOperation();
	const inspect = (action: string | null) =>
		check.run(
			() => Benchmarks.environment(action),
			(env) => state.set(env as Setup),
		);
	effect(() => {
		untracked(() => inspect(null));
	});
	return (
		<View class="gap-4">
			<Heading title={tr("Runner environment", "运行环境")} />
			<If when={check.busy()}>
				<Caption text={tr("Checking dependencies…", "正在检查依赖…")} />
			</If>
			<If when={state()}>
				{(env) => (
					<View class="gap-2">
						<Caption
							text={
								"Docker · " +
								env().docker +
								"     Harbor · " +
								env().harbor +
								"     " +
								tr("Verifier image", "校验器镜像") +
								" · " +
								env().verifierImage
							}
						/>
						<Caption
							text={
								tr("Docker installer", "Docker 安装程序") +
								" · " +
								env().dockerInstallUrl
							}
						/>
					</View>
				)}
			</If>
			<Caption
				text={tr(
					"Harbor and verifier setup download dependencies to this machine.",
					"设置 Harbor 和校验器时会下载依赖到本机。",
				)}
			/>
			<View class="flex-row flex-wrap gap-2">
				<Action
					label={tr("Check again", "重新检查")}
					disabled={check.busy()}
					onPress={() => inspect(null)}
				/>
				<Action
					label={tr("Start Docker", "启动 Docker")}
					disabled={check.busy()}
					onPress={() => inspect("startDocker")}
				/>
				<Action
					label={tr("Install Harbor", "安装 Harbor")}
					disabled={check.busy()}
					onPress={() => inspect("installHarbor")}
				/>
				<Action
					label={tr("Prepare verifier", "准备校验器")}
					disabled={check.busy()}
					onPress={() => inspect("prepareVerifier")}
				/>
			</View>
		</View>
	);
};

/**
 * Use the native checkbox for keyboard and assistive selection.
 */
const Option = (props: {
	/**
	 * Localized visible name.
	 */
	label: string;
	/**
	 * Current selection.
	 */
	checked: boolean;
	/**
	 * Invert this selection.
	 */
	toggle: () => void;
}) => (
	<Checkbox
		class="flex-row items-center gap-2 py-1"
		checked={props.checked}
		onChange={props.toggle}
		accessibilityLabel={props.label}
	>
		<View
			class="size-4 rounded border border-border items-center justify-center"
			classList={{ "bg-primary": props.checked }}
		>
			<If when={props.checked}>
				<Icon icon={Check} size={12} class="text-primary-foreground" />
			</If>
		</View>
		<Text class="text-sm text-foreground">{props.label}</Text>
	</Checkbox>
);

/**
 * A mounted version fixes the case order and runner for the entire configuration.
 */
const Configure = (props: {
	/**
	 * Workspace attachment selected in the shell.
	 */
	mount: Mount;
	/**
	 * Version displayed for evaluation.
	 */
	detail: Detail;
}) => {
	const doc = props.detail.document;
	const harbor = doc.runner.kind === "harbor";
	const agents = (Object.keys(AGENTS) as Kind[])
		.filter((kind) => !harbor || kind !== "workbuddy")
		.map((kind) => ({
			kind,
			selected: signal(kind === "codex"),
			model: signal(""),
			mode: signal(""),
		}));
	const cases = doc.cases.map((item) => ({ item, selected: signal(true) }));
	const edits = signal(false),
		commands = signal("deny"),
		repetitions = signal(1);
	const issues = signal<Problem[]>([]);
	const start = useOperation();
	const launch = () => {
		if (workspace() !== props.mount.workspaceId)
			return notify(
				tr(
					"The workspace changed. Open its mounted benchmark to configure a run.",
					"工作区已更改，请打开已挂载的 Benchmark 配置评测。",
				),
			);
		const profiles = agents
			.filter((a) => a.selected())
			.map((a) => ({
				agentKind: a.kind,
				model: a.model().trim() || null,
				mode: a.mode().trim() || null,
			}));
		const positions = cases.flatMap((c, i) => (c.selected() ? [i] : []));
		if (!profiles.length || !positions.length)
			return notify(
				tr(
					"Select at least one agent and one case.",
					"请至少选择一个 Agent 和一个用例。",
				),
			);
		if (harbor && profiles.some((p) => !p.model))
			return notify(
				tr(
					"Each Harbor profile needs a model.",
					"请为每个 Harbor 配置指定模型。",
				),
			);
		issues.set([]);
		start.run(
			() =>
				Benchmarks.launch({
					workspaceId: props.mount.workspaceId,
					mountId: props.mount.id,
					versionId: props.mount.versionId,
					allowEdits: edits(),
					commandExecution: commands(),
					options: {
						casePositions: positions.length === cases.length ? null : positions,
						repetitions: repetitions(),
						profiles,
						runner: doc.runner,
					},
				}),
			(data) => {
				const result = data as Launch;
				if ("id" in result) showRun(result.id);
				else issues.set(result.issues);
			},
		);
	};
	return (
		<View class="gap-4">
			<Heading title={doc.name} />
			<Caption
				text={
					"v" +
					props.detail.versionNumber +
					" · " +
					cases.length +
					tr(" cases · ", " 个用例 · ") +
					doc.runner.kind
				}
			/>
			<Caption
				text={
					harbor
						? tr(
								"Choose agents and specify each Harbor model.",
								"选择 Agent 并指定各自的 Harbor 模型。",
							)
						: tr(
								"Choose agents. Leave model and mode blank to use local defaults.",
								"选择 Agent。模型和模式留空时，使用本地默认配置。",
							)
				}
			/>
			{agents.map((a) => (
				<View class="flex-row items-center gap-2">
					<View class="w-[140px]">
						<Option
							label={AGENTS[a.kind].name}
							checked={a.selected()}
							toggle={() => a.selected.set(!a.selected())}
						/>
					</View>
					<View class="flex-1">
						<Field
							placeholder={tr("Model", "模型")}
							value={a.model()}
							onChange={(v) => a.model.set(v)}
						/>
					</View>
					<View class="flex-1">
						<Field
							placeholder={tr("Mode", "模式")}
							value={a.mode()}
							onChange={(v) => a.mode.set(v)}
						/>
					</View>
				</View>
			))}
			<View class="flex-row flex-wrap items-center gap-3">
				<Option
					label={tr("Allow file edits", "允许编辑文件")}
					checked={edits()}
					toggle={() => edits.set(!edits())}
				/>
				<Caption text={tr("Commands", "命令执行")} />
				{["deny", "ask", "allow"].map((mode, i) => (
					<Action
						label={
							[tr("Deny", "禁止"), tr("Ask", "询问"), tr("Allow", "允许")][i]
						}
						primary={commands() === mode}
						onPress={() => commands.set(mode)}
					/>
				))}
			</View>
			<View class="flex-row items-center gap-3">
				<Caption text={tr("Repetitions", "重复次数")} />
				<Action
					label={tr("Fewer", "减少")}
					disabled={repetitions() <= 1}
					onPress={() => repetitions.update((n) => n - 1)}
				/>
				<Text class="text-sm text-foreground">{repetitions()}</Text>
				<Action
					label={tr("More", "增加")}
					disabled={repetitions() >= 10}
					onPress={() => repetitions.update((n) => n + 1)}
				/>
			</View>
			<Caption text={tr("Cases", "评测用例")} />
			{cases.map((c) => (
				<Option
					label={c.item.name + " · " + c.item.timeoutMinutes + " min"}
					checked={c.selected()}
					toggle={() => c.selected.set(!c.selected())}
				/>
			))}
			<View class="self-start">
				<Action
					primary
					disabled={start.busy()}
					label={tr("Check and run", "检查并开始评测")}
					onPress={launch}
				/>
			</View>
			{start.busy() && (
				<Caption
					text={tr(
						"Checking agents and dependencies…",
						"正在检查 Agent 和依赖…",
					)}
				/>
			)}
			{issues().map((problem) => (
				<Text class="text-sm text-destructive">
					{(problem.agent
						? AGENTS[problem.agent].name
						: problem.position === null
							? tr("Environment", "环境")
							: cases[problem.position].item.name) +
						" · " +
						problem.kind}
				</Text>
			))}
		</View>
	);
};

export { Configure, Environment };
