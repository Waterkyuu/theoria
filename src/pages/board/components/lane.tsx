import {
	computed,
	createAnimatedValue,
	List,
	type ListRef,
	Text,
	View,
} from "nsh";
import { Icon } from "nsh-icon";
import { Clock, GripVertical } from "nsh-icon-lucide";
import { tr } from "../../../utils/i18n";
import { AGENTS } from "../../../constants/agents";
import type { Activity, Status } from "../../../types/board";

type LaneProps = {
	/**
	 * Persisted status key.
	 */
	status: Status;
	/**
	 * Current position in reading order.
	 */
	index: number;
	/**
	 * Number of columns at the current window width.
	 */
	columns: number;
	/**
	 * Height of each board row.
	 */
	height: number;
	/**
	 * Current snapshot for this column only.
	 */
	items: Activity[];
	/**
	 * Save a handle for jumping to a search result.
	 */
	listRef: (ref: ListRef) => void;
	/**
	 * Reorder the LANES after a keyboard or drag gesture.
	 */
	move: (from: number, to: number) => void;
};

const STATUSES: Status[] = ["Running", "Waiting", "Finished", "Failed"];

const LANES = {
	Running: {
		title: () => tr("Running", "运行中"),
		detail: () => tr("In progress", "正在执行"),
		dot: "bg-info",
	},
	Waiting: {
		title: () => tr("Awaiting user", "等待用户"),
		detail: () => tr("Needs an answer to continue", "需要回答后继续"),
		dot: "bg-warning",
	},
	Finished: {
		title: () => tr("Finish", "已完成"),
		detail: () => tr("Successful", "已完成"),
		dot: "bg-success",
	},
	Failed: {
		title: () => tr("Error", "异常"),
		detail: () => tr("Needs attention", "需要处理"),
		dot: "bg-destructive",
	},
};

/**
 * Render one recycled list cell without retaining a previous activity's data.
 *
 * @example
 * <ActivityCard item={activity()} />
 */
const ActivityCard = (props: {
	/**
	 * Current activity of the recycled cell.
	 */
	item: Activity;
}) => {
	const date = computed(() => new Date(props.item.updatedAtMs));
	const usage = computed(() => {
		const context = props.item.usage;
		if (!context?.window || props.item.agent === "workbuddy") return null;
		return Math.min(100, (context.used * 100) / context.window);
	});
	return (
		<View class="px-1 pb-3">
			<View class="h-[192px] w-full max-w-[288px] gap-3 rounded-xl border border-border bg-background p-3">
				<View class="flex-row items-center gap-1">
					<Text class="flex-1 truncate text-xs">
						{LANES[props.item.status].detail()}
					</Text>
					<Icon icon={AGENTS[props.item.agent].icon} size={14} />
					<Text class="text-xs text-accent-foreground">
						{AGENTS[props.item.agent].name}
					</Text>
				</View>
				<Text class="line-clamp-2 text-sm font-medium">
					{props.item.title ?? tr("Untitled task", "未命名任务")}
				</Text>
				<If when={usage() !== null}>
					<View class="gap-1">
						<View class="flex-row justify-between">
							<Text class="text-xs text-muted-foreground">
								{tr("Context usage", "上下文占用")}
							</Text>
							<Text class="text-xs text-muted-foreground">
								{Math.round(usage() ?? 0)}%
							</Text>
						</View>
						<View class="h-1 rounded-full bg-border">
							<View
								class="h-full rounded-full"
								classList={{
									"bg-warning": (usage() ?? 0) >= 80,
									"bg-info": (usage() ?? 0) < 80,
								}}
								style={{ width: `${usage() ?? 0}%` }}
							/>
						</View>
					</View>
				</If>
				<View class="flex-1" />
				<View class="flex-row items-center gap-2 border-t border-border pt-2 text-muted-foreground">
					<Text class="flex-1 text-xs">
						{date().toISOString().slice(11, 16) + " UTC"}
					</Text>
					<Icon icon={Clock} size={14} />
					<Text class="text-xs">
						{date().toISOString().slice(5, 10).replace("-", "/")}
					</Text>
				</View>
			</View>
		</View>
	);
};

/**
 * Bind native drag translations to the whole lane. Keyboard users can move
 * the same lane one position at a time with the arrow keys.
 *
 * @example
 * <Lane {...lane} />
 */
const Lane = (props: LaneProps) => {
	const x = createAnimatedValue(0);
	const y = createAnimatedValue(0);
	let width = 0;
	const title = computed(() => LANES[props.status].title());
	return (
		<View
			class="min-w-0 flex-1 rounded-2xl bg-muted p-2"
			style={{ transform: [{ translateX: x }, { translateY: y }] }}
			onLayout={({ bounds }) => {
				width = bounds.size.width;
			}}
		>
			<View class="flex-row items-center gap-2 px-2 py-[10px]">
				<View
					focusable
					accessibilityLabel={tr("Drag", "拖动") + " " + title()}
					class="rounded-md p-1 text-accent-foreground hover:bg-sidebar-accent focus-visible:bg-sidebar-accent"
					pan={{ x, y }}
					onPanEnd={({ cancelled, translation }) => {
						x.set(0);
						y.set(0);
						if (cancelled) return;
						const cols = props.columns;
						const dx = Math.round(translation.x / (width + 16));
						const dy = Math.round(translation.y / (props.height + 16));
						const col = Math.min(
							cols - 1,
							Math.max(0, (props.index % cols) + dx),
						);
						const row = Math.min(
							STATUSES.length / cols - 1,
							Math.max(0, Math.floor(props.index / cols) + dy),
						);
						props.move(props.index, row * cols + col);
					}}
					onKeyDown={({ key }) => {
						if (key === "ArrowLeft" || key === "ArrowUp")
							props.move(props.index, props.index - 1);
						if (key === "ArrowRight" || key === "ArrowDown")
							props.move(props.index, props.index + 1);
					}}
				>
					<Icon icon={GripVertical} size={16} />
				</View>
				<View class={LANES[props.status].dot + " size-[10px] rounded-full"} />
				<Text class="truncate text-sm font-medium">{title()}</Text>
				<Text class="text-sm text-accent-foreground">{props.items.length}</Text>
			</View>
			<If when={props.items.length === 0}>
				<Text class="py-10 text-center text-xs text-muted-foreground">
					{tr("No tasks in this status", "此状态下暂无任务")}
				</Text>
			</If>
			<List
				class="flex-1"
				each={props.items}
				keyExtractor={(item) => item.id}
				ref={props.listRef}
				estimatedItemSize={204}
			>
				{(item) => <ActivityCard item={item()} />}
			</List>
		</View>
	);
};

export { Lane, STATUSES, LANES };
