import { computed, signal, Text, View, windowSize } from "nsh";
import { Button } from "nsh/base";
import { Icon } from "nsh-icon";
import { ArrowUp, CircleCheck, SlidersHorizontal } from "nsh-icon-lucide";
import { collapsed } from "../stores/desktop";
import { tr } from "../utils/i18n";
import { useAgentMenu } from "../hooks/use-agent-menu";
import { AGENTS } from "../constants/agents";
import { type Kind } from "../types/work";

type Picker = ReturnType<typeof useAgentMenu>;

type SendProps = {
	/**
	 * Spoken action name for the icon-only button.
	 */
	label: string;
	/**
	 * Mirror the Enter submission guard.
	 */
	disabled: boolean;
	/**
	 * Dispatch the current draft.
	 */
	send: () => void;
};
type EnvironmentProps = {
	/**
	 * Shared open menu and local agent status.
	 */
	picker: Picker;
};
type AgentListProps = EnvironmentProps & {
	/**
	 * Omit to inspect all agents without changing selections.
	 */
	choose?: (kind: Kind) => void;
};

/**
 * Use the same submission affordance in initial and follow-up messages.
 *
 * @example
 * <Send label="Send task" disabled={busy()} send={send} />
 */
const Send = (props: SendProps) => {
	return (
		<Button
			accessibilityLabel={props.label}
			class="size-8 items-center justify-center rounded-full bg-primary disabled:opacity-20"
			disabled={props.disabled}
			onPress={props.send}
		>
			<Icon icon={ArrowUp} size={16} class="text-primary-foreground" />
		</Button>
	);
};

/**
 * Share one set of probes between the read-only inspector and running choices.
 *
 * @example
 * <AgentList picker={picker} choose={choose} />
 */
const AgentList = (props: AgentListProps) => {
	const { running, rows, selected, processes, probe } = props.picker;
	const choosing = !!props.choose;
	const config = (kind: Kind) => {
		const status = probe(kind);
		if (status.error()) return tr("Login check failed", "登录检查失败");
		const result = status();
		if (!result) return tr("Checking…", "检查中…");
		return (
			[result.model, result.mode].filter(Boolean).join(" · ") ||
			tr("Unavailable", "不可用")
		);
	};
	const installation = (kind: Kind) => {
		const result = probe(kind)();
		if (!result) return "—";
		if (!result.installed) return tr("Not installed", "未安装");
		return result.loggedIn
			? tr("Installed", "已安装")
			: tr("Not signed in", "未登录");
	};
	return (
		<View class="gap-1 rounded-lg border border-border bg-background p-2 shadow-lg">
			<View class="flex-row items-center justify-between p-2">
				<Text class="text-sm font-semibold text-foreground">
					{choosing
						? tr("Running Agents", "已启动的 Agent")
						: tr("Agent environment", "Agent 环境")}
				</Text>
				<Text class="text-xs text-muted-foreground">
					{choosing
						? "/agent"
						: running().length + " " + tr("running", "个已启动")}
				</Text>
			</View>
			<If when={choosing && !rows().length}>
				<Text class="p-2 text-xs text-muted-foreground">
					{processes.loading()
						? tr("Checking…", "检查中…")
						: tr("No running Agents", "没有已启动的 Agent")}
				</Text>
			</If>
			<Each of={rows()}>
				{(kind) => (
					<Button
						class="h-14 flex-row items-center gap-3 rounded-md px-2 hover:bg-muted"
						disabled={!choosing}
						onPress={() => props.choose?.(kind())}
					>
						<Icon
							icon={AGENTS[kind()].icon}
							size={21}
							class="text-foreground"
						/>
						<View class="min-w-0 flex-1 gap-1">
							<Text class="text-sm text-foreground">{AGENTS[kind()].name}</Text>
							<Text
								style={{ numberOfLines: 1 }}
								class="text-xs text-muted-foreground"
							>
								{config(kind())}
							</Text>
						</View>
						<View class="items-end gap-1">
							<View class="flex-row items-center gap-1">
								<View
									class={
										running().includes(kind())
											? "size-2 rounded-full bg-success"
											: "size-2 rounded-full bg-muted-foreground"
									}
								/>
								<Text class="text-xs text-foreground">
									{running().includes(kind())
										? tr("Running", "已启动")
										: tr("Not started", "未启动")}
								</Text>
							</View>
							<If when={!choosing}>
								<Text class="text-[11px] text-muted-foreground">
									{installation(kind())}
								</Text>
							</If>
						</View>
						<If when={choosing && selected().includes(kind())}>
							<Icon icon={CircleCheck} size={16} class="text-foreground" />
						</If>
					</Button>
				)}
			</Each>
			<If when={!choosing}>
				<Text class="p-2 text-xs text-muted-foreground">
					{tr(
						"Installation, process, and current configuration for local Agents",
						"本机 Agent 的安装、启动和当前配置",
					)}
				</Text>
			</If>
		</View>
	);
};

/**
 * Track pointer movement in surface coordinates so moving the trigger itself
 * cannot offset the next drag event. Keep the inspector inside the window.
 *
 * @example
 * <Environment picker={picker} />
 */
const Environment = (props: EnvironmentProps) => {
	const { menu } = props.picker;
	const offset = signal({ right: 20, bottom: 24 });
	let origin = { x: 0, y: 0 };
	const width = computed(() => windowSize().width - (collapsed() ? 0 : 287));
	const position = computed(() => ({
		right: Math.max(8, Math.min(offset().right, width() - 52)),
		bottom: Math.max(8, Math.min(offset().bottom, windowSize().height - 52)),
	}));
	return (
		<>
			<If when={menu() === "environment"}>
				<Button class="absolute inset-0" onPress={() => menu.set(null)} />
				<View
					class="absolute w-[360px]"
					style={{
						right: Math.max(8, Math.min(position().right, width() - 368)),
						bottom:
							position().bottom + 400 < windowSize().height
								? position().bottom + 56
								: Math.max(8, position().bottom - 350),
					}}
				>
					<AgentList picker={props.picker} />
				</View>
			</If>
			<View
				class="absolute"
				style={position()}
				onMoveShouldSetResponderCapture={(_, state) =>
					Math.hypot(state.dx, state.dy) > 6
				}
				onResponderGrant={(e) => {
					origin = {
						x: position().right + e.pageX,
						y: position().bottom + e.pageY,
					};
					menu.set(null);
				}}
				onResponderMove={(e) =>
					offset.set({ right: origin.x - e.pageX, bottom: origin.y - e.pageY })
				}
				onResponderTerminationRequest={() => false}
			>
				<Button
					class="size-11 items-center justify-center rounded-full border border-input bg-background shadow-lg"
					accessibilityLabel={tr("View Agent environment", "查看 Agent 环境")}
					onPress={() =>
						menu.set(menu() === "environment" ? null : "environment")
					}
				>
					<Icon icon={SlidersHorizontal} size={18} class="text-foreground" />
					<View class="absolute right-[11px] top-[6px] size-2 rounded-full border border-background bg-success" />
				</Button>
			</View>
		</>
	);
};

export { AgentList, Environment, Send };
