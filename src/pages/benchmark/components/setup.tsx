import { effect, signal, Text, untracked, View } from "nsh";
import { Checkbox, NumberInput, Radio, RadioGroup } from "nsh/base";
import { Icon } from "nsh-icon";
import { Check } from "nsh-icon-lucide";
import { Benchmarks } from "theoria-native";
import { Action, Caption, Field, Heading } from "~/components/ui/controls";
import { notify, workspace, showRun } from "~/stores/desktop";
import { t } from "nsh/i18n";
import { type Mount } from "~/types/navigation";
import { useOperation } from "~/hooks/use-benchmark";
import { type Detail } from "~/types/benchmark";
import { AGENTS } from "~/constants/agents";
import { type Kind } from "~/types/work";

type Dependency =
	"missing" | "versionMismatch" | "wrongEngine" | "ready" | "unavailable";

type Setup = {
	/** Docker engine probe. */
	docker: Dependency;
	/** Pinned Harbor CLI probe. */
	harbor: Dependency;
	/** Locally cached verifier image probe. */
	verifierImage: Dependency;
	/** Platform-specific Docker installation page. */
	dockerInstallUrl: string;
};
type Problem = {
	/** Missing requirement. */
	kind:
		| "AgentNotInstalled"
		| "AgentNotAuthenticated"
		| "AgentCheckFailed"
		| "AssetUnavailable"
		| "VerifierUnavailable"
		| "RunnerUnavailable"
		| "EnvironmentUnavailable";
	/** Product associated with a failed probe. */
	agent: Kind | null;
	/** Index of the case missing required files. */
	position: number | null;
};
type Launch =
	| {
			/** Newly created task. */
			id: string;
	  }
	| {
			/** Failed preflight checks. */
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
			<Heading title={t("environment.runner")} />
			<If when={check.busy()}>
				<Caption text={t("environment.checking")} />
			</If>
			<If when={state()}>
				{(env) => (
					<View class="gap-2">
						<Caption
							text={
								"Docker · " +
								t(`dependency.${env().docker}`) +
								"     Harbor · " +
								t(`dependency.${env().harbor}`) +
								"     " +
								t("environment.verifierImage") +
								" · " +
								t(`dependency.${env().verifierImage}`)
							}
						/>
						<Caption
							text={
								t("environment.dockerInstaller") +
								" · " +
								env().dockerInstallUrl
							}
						/>
					</View>
				)}
			</If>
			<Caption text={t("environment.downloadHint")} />
			<View class="flex-row flex-wrap gap-2">
				<Action
					label={t("environment.recheck")}
					disabled={check.busy()}
					onPress={() => inspect(null)}
				/>
				<Action
					label={t("environment.startDocker")}
					disabled={check.busy()}
					onPress={() => inspect("startDocker")}
				/>
				<Action
					label={t("environment.installHarbor")}
					disabled={check.busy()}
					onPress={() => inspect("installHarbor")}
				/>
				<Action
					label={t("environment.prepareVerifier")}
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
	/** Localized visible name. */
	label: string;
	/** Current selection. */
	checked: boolean;
	/** Invert this selection. */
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
	/** Workspace attachment selected in the shell. */
	mount: Mount;
	/** Version displayed for evaluation. */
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
			return notify(t("evaluation.workspaceChanged"));
		const profiles = agents
			.filter((a) => a.selected())
			.map((a) => ({
				agentKind: a.kind,
				model: a.model().trim() || null,
				mode: a.mode().trim() || null,
			}));
		const positions = cases.flatMap((c, i) => (c.selected() ? [i] : []));
		if (!profiles.length || !positions.length)
			return notify(t("evaluation.chooseAgentAndCase"));
		if (harbor && profiles.some((p) => !p.model))
			return notify(t("evaluation.missingModel"));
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
					t("evaluation.runner", {
						count: cases.length,
						runner: doc.runner.kind,
					})
				}
			/>
			<Caption
				text={
					harbor ? t("evaluation.harborAgents") : t("evaluation.localAgents")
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
							placeholder={t("evaluation.model")}
							value={a.model()}
							onChange={(v) => a.model.set(v)}
						/>
					</View>
					<View class="flex-1">
						<Field
							placeholder={t("evaluation.mode")}
							value={a.mode()}
							onChange={(v) => a.mode.set(v)}
						/>
					</View>
				</View>
			))}
			<View class="flex-row flex-wrap items-center gap-3">
				<Option
					label={t("evaluation.allowEdits")}
					checked={edits()}
					toggle={() => edits.set(!edits())}
				/>
				<Caption text={t("evaluation.commands")} />
				<RadioGroup
					axis="horizontal"
					accessibilityLabel={t("evaluation.commands")}
					class="flex-row gap-3"
				>
					{["deny", "ask", "allow"].map((mode, i) => (
						<Radio
							checked={commands() === mode}
							onChange={() => commands.set(mode)}
							class="items-center justify-center rounded-md border border-border px-3 py-2 text-foreground hover:bg-muted checked:border-primary checked:bg-primary checked:text-primary-foreground"
						>
							<Text class="text-sm">
								{
									[
										t("evaluation.deny"),
										t("evaluation.ask"),
										t("evaluation.allow"),
									][i]
								}
							</Text>
						</Radio>
					))}
				</RadioGroup>
			</View>
			<View class="flex-row items-center gap-3">
				<Caption text={t("evaluation.repetitions")} />
				<NumberInput
					accessibilityLabel={t("evaluation.repetitions")}
					value={repetitions()}
					min={1}
					max={10}
					onChange={({ value }) => repetitions.set(value ?? 1)}
					class="h-9 w-[208px] flex-row items-center gap-2"
					inputClass="flex-1 text-center text-sm text-foreground"
					decrementButtonClass="rounded-md border border-border px-3 py-2 hover:bg-muted disabled:opacity-40"
					incrementButtonClass="rounded-md border border-border px-3 py-2 hover:bg-muted disabled:opacity-40"
					decrementButton={
						<Text class="text-sm text-foreground">{t("evaluation.fewer")}</Text>
					}
					incrementButton={
						<Text class="text-sm text-foreground">{t("evaluation.more")}</Text>
					}
				/>
			</View>
			<Caption text={t("evaluation.cases")} />
			{cases.map((c) => (
				<Option
					label={
						c.item.name +
						" · " +
						t("units.minutes", { count: c.item.timeoutMinutes })
					}
					checked={c.selected()}
					toggle={() => c.selected.set(!c.selected())}
				/>
			))}
			<View class="self-start">
				<Action
					primary
					disabled={start.busy()}
					label={t("evaluation.run")}
					onPress={launch}
				/>
			</View>
			{start.busy() && <Caption text={t("evaluation.checking")} />}
			{issues().map((problem) => (
				<Text class="text-sm text-destructive">
					{(problem.agent
						? AGENTS[problem.agent].name
						: problem.position === null
							? t("evaluation.environment")
							: cases[problem.position].item.name) +
						" · " +
						t(`preflight.${problem.kind}`)}
				</Text>
			))}
		</View>
	);
};

export { Configure, Environment };
