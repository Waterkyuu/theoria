import {
	computed,
	effect,
	resource,
	Scroll,
	signal,
	Text,
	View,
	windowSize,
} from "nsh";
import { Button, Input } from "nsh/base";
import { Icon } from "nsh-icon";
import { ChevronDown, CircleCheck, Puzzle, ShieldCheck } from "nsh-icon-lucide";
import { Work } from "theoria-native";
import {
	go,
	refresh,
	revision,
	Workspaces,
	workspace,
} from "../../stores/desktop";
import { Header } from "../../components/ui/controls";
import { report } from "../../utils/error";
import { tr } from "../../utils/i18n";
import { AgentList, Environment, Send } from "../../components/work-controls";
import { useAgentMenu } from "../../hooks/use-agent-menu";
import { AGENTS } from "../../constants/agents";
import { toggle } from "../../utils/selection";
import { type Kind, type Skill } from "../../types/work";
import { Permission } from "./components/permission";

/**
 * Keep the prompt independent from menus and only attach explicit skill IDs
 * to personal tasks. Workspace mounts are resolved by the native service.
 */
const Compose = () => {
	const spaces = Workspaces();
	const prompt = signal("");
	const picker = useAgentMenu();
	const { menu, selected, probe } = picker;
	const files = signal("allow_edits");
	const commands = signal("allow");
	const busy = signal(false);
	const name = computed(
		() =>
			spaces().find((space) => space.id === workspace())?.name ?? workspace(),
	);
	const skills = resource(
		() => [workspace(), revision()] as const,
		async ([scope]) => (await Work.skills(scope)) as Skill[],
	);
	const chosen = signal<string[]>([]);
	const count = computed(() =>
		workspace() ? (skills()?.length ?? 0) : chosen().length,
	);
	const disabled = computed(
		() => busy() || !prompt().trim() || selected().length === 0,
	);
	effect(() => {
		if (skills.error()) report(skills.error());
	});
	/**
	 * Remove the slash that invoked the chooser without stripping path separators.
	 *
	 * @example
	 * choose("codex")
	 */
	const choose = (kind: Kind) => {
		selected.update((list) => toggle(list, kind));
		prompt.update((value) => value.replace(/\/\s*$/, ""));
		menu.set(null);
	};
	/**
	 * Freeze controls into one task before navigating to the live transcript.
	 */
	const send = async () => {
		if (disabled()) return;
		busy.set(true);
		try {
			const id = await Work.prepare({
				workspaceId: workspace(),
				prompt: prompt().trim(),
				agents: selected().map((kind) => ({
					kind,
					model: probe(kind)()?.model ?? null,
					mode: probe(kind)()?.mode ?? null,
				})),
				fileAccess: files(),
				commandExecution: commands(),
				skillIds: workspace() ? [] : chosen(),
			});
			// Dispatch before navigating. Closing the page must not cancel the native run.
			Work.execute(id).catch(report).finally(refresh);
			refresh();
			go({ name: "work", id });
		} catch (error) {
			report(error);
		} finally {
			busy.set(false);
		}
	};
	return (
		<View class="flex-1 bg-background">
			<If when={name()}>
				<Header title={name() + " / " + tr("New task", "新任务")} />
			</If>
			<Button class="flex-1" onPress={() => menu.set(null)} />
			<View class="px-6 pb-6">
				<View class="w-full max-w-[720px] self-center gap-2">
					<If when={menu() === "agents"}>
						<AgentList picker={picker} choose={choose} />
					</If>
					<If when={menu() === "skills"}>
						<View class="ml-16 w-64 rounded-lg border border-border bg-background p-2 shadow-lg">
							<If
								when={skills()?.length}
								else={
									<Text class="p-2 text-xs text-muted-foreground">
										{skills.loading()
											? tr("Loading…", "加载中…")
											: tr("No skills are available", "暂无可用技能")}
									</Text>
								}
							>
								<Scroll
									style={{ height: Math.min(4, skills()?.length ?? 0) * 64 }}
								>
									<Each of={skills()} key={(skill) => skill.id}>
										{(skill) => (
											<Button
												disabled={!!workspace()}
												class="h-16 flex-row items-center gap-2 rounded-md px-3 hover:bg-muted"
												onPress={() =>
													chosen.update((ids) => toggle(ids, skill().id))
												}
											>
												<Icon icon={Puzzle} size={16} class="text-foreground" />
												<View class="min-w-0 flex-1 gap-1">
													<Text
														class="text-sm text-foreground"
														style={{ numberOfLines: 1 }}
													>
														{skill().name}
													</Text>
													<Text
														class="text-xs text-muted-foreground"
														style={{ numberOfLines: 2 }}
													>
														{skill().description}
													</Text>
												</View>
												<If
													when={!!workspace() || chosen().includes(skill().id)}
												>
													<Icon
														icon={CircleCheck}
														size={16}
														class="text-foreground"
													/>
												</If>
											</Button>
										)}
									</Each>
								</Scroll>
							</If>
						</View>
					</If>
					<If when={menu() === "permissions"}>
						<View class="mr-10 w-64 self-end gap-1 rounded-lg border border-border bg-background p-2 shadow-lg">
							<Permission
								title={tr("File access", "文件访问")}
								selected={files()}
								choose={(v) => files.set(v)}
								values={[
									["read_only", tr("Read-only files", "只读文件")],
									["allow_edits", tr("Allow file edits", "允许编辑文件")],
								]}
							/>
							<Permission
								title={tr("Command execution", "命令执行")}
								selected={commands()}
								choose={(v) => commands.set(v)}
								values={[
									["deny", tr("Deny commands", "禁止执行命令")],
									["ask", tr("Ask before commands", "执行前询问")],
									["allow", tr("Allow commands", "允许执行命令")],
								]}
							/>
						</View>
					</If>
					<View
						testID="task-composer"
						class="rounded-2xl border border-input bg-card shadow-md"
					>
						<Input
							testID="task-prompt"
							value={prompt()}
							multiline
							submitBehavior="submit"
							onSubmit={send}
							class="h-24 px-4 pb-2 pt-4 text-sm leading-5 text-foreground"
							onFocus={() => menu.set(null)}
							onChange={({ value }) => {
								prompt.set(value);
								menu.set(value.trimEnd().endsWith("/") ? "agents" : null);
							}}
							placeholder={tr(
								"Describe a task, type / to select a running Agent",
								"描述任务，输入 / 选择已启动的 Agent",
							)}
						/>
						<View class="flex-row items-center gap-1 border-t border-border p-2">
							<Button
								testID="task-agents"
								class="h-8 flex-row items-center gap-1 rounded-md px-2 hover:bg-muted"
								accessibilityLabel={
									selected().length + " " + tr("Agents selected", "个 Agent")
								}
								onPress={() => menu.set(menu() === "agents" ? null : "agents")}
							>
								<Each of={selected()}>
									{(kind) => (
										<Icon
											icon={AGENTS[kind()].icon}
											size={16}
											class="text-foreground"
										/>
									)}
								</Each>
								<Text class="text-xs text-foreground">{selected().length}</Text>
								<Icon
									icon={ChevronDown}
									size={14}
									class="text-muted-foreground"
								/>
							</Button>
							<Button
								testID="task-skills"
								class="h-8 flex-row items-center gap-1 rounded-md px-2 hover:bg-muted"
								accessibilityLabel={count() + " " + tr("skills", "个技能")}
								onPress={() => menu.set(menu() === "skills" ? null : "skills")}
							>
								<Icon icon={Puzzle} size={16} class="text-muted-foreground" />
								<Text class="text-xs text-foreground">{count()}</Text>
								<Icon
									icon={ChevronDown}
									size={14}
									class="text-muted-foreground"
								/>
							</Button>
							<View class="flex-1" />
							<If when={windowSize().width >= 1040}>
								<Button
									testID="task-permissions"
									class="h-8 flex-row items-center gap-1 rounded-md px-2 hover:bg-muted"
									onPress={() =>
										menu.set(menu() === "permissions" ? null : "permissions")
									}
								>
									<Icon
										icon={ShieldCheck}
										size={16}
										class="text-muted-foreground"
									/>
									<Text class="text-xs text-muted-foreground">
										{files() === "allow_edits"
											? tr("Workspace write access", "可写入工作区")
											: tr("Read-only files", "只读文件")}
									</Text>
									<Icon
										icon={ChevronDown}
										size={14}
										class="text-muted-foreground"
									/>
								</Button>
							</If>
							<Send
								label={tr("Send task", "发送任务")}
								disabled={disabled()}
								send={send}
							/>
						</View>
					</View>
					<View class="flex-row justify-between px-2">
						<Text class="text-[11px] leading-4 text-accent-foreground">
							{tr(
								"Enter to send, Shift + Enter for a new line",
								"Enter 发送，Shift + Enter 换行",
							)}
						</Text>
						<If when={name()}>
							<Text class="text-[11px] text-muted-foreground">{name()}</Text>
						</If>
					</View>
				</View>
			</View>
			<Environment picker={picker} />
		</View>
	);
};

export { Compose };
