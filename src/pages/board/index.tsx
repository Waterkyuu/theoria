import {
	computed,
	LayoutAnimation,
	List,
	type ListRef,
	reduceMotion,
	Scroll,
	type ScrollRef,
	signal,
	Storage,
	Text,
	View,
	windowSize,
} from "nsh";
import { Button } from "nsh/base";
import { Icon } from "nsh-icon";
import { Search } from "nsh-icon-lucide";
import { Shell } from "theoria-native";
import { Caption, Field, Header } from "../../components/ui/controls";
import { notify } from "../../stores/desktop";
import { report } from "../../utils/error";
import { tr } from "../../utils/i18n";
import { Modal } from "../../components/ui/modal";
import { AGENTS } from "../../constants/agents";
import type { Activity, Status, BoardEvent } from "../../types/board";
import { Lane, STATUSES, LANES } from "./components/lane";

const ORDER_KEY = "theoria.board.columns";

/**
 * Preserve valid column positions and restore missing columns exactly once.
 *
 * @example
 * restoreOrder("Waiting,Running")
 */
const restoreOrder = (saved: string) => {
	const keys = saved.split(",");
	return STATUSES.slice().sort((left, right) => {
		const a = keys.indexOf(left);
		const b = keys.indexOf(right);
		return (a < 0 ? keys.length : a) - (b < 0 ? keys.length : b);
	});
};

/**
 * Keep live activities inside the board's reactive owner. The native Stop
 * returned by onBoard is released by NSH when the route unmounts.
 */
const Board = () => {
	const activities = signal<Activity[]>([]);
	const failed = signal(false);
	const order = signal(STATUSES);
	const searching = signal(false);
	const query = signal("");
	const filter = signal<Status | null>(null);
	const lists: Partial<Record<Status, ListRef>> = {};
	let outer: ScrollRef | undefined;
	const columns = computed(() =>
		windowSize().width >= 1280 ? 4 : windowSize().width >= 1024 ? 2 : 1,
	);
	const height = computed(() => Math.max(512, windowSize().height - 92));
	const groups = computed(() => {
		const rows: Record<Status, Activity[]> = {
			Running: [],
			Waiting: [],
			Finished: [],
			Failed: [],
		};
		for (const activity of activities()) rows[activity.status].push(activity);
		return rows;
	});
	const results = computed(() => {
		const term = query().trim().toLowerCase();
		return order()
			.filter((status) => !filter() || status === filter())
			.flatMap((status) =>
				groups()[status].filter(
					(item) =>
						AGENTS[item.agent].name.toLowerCase().includes(term) ||
						item.title?.toLowerCase().includes(term),
				),
			);
	});
	/**
	 * Reveal the selected row even if it is in a second grid row off screen.
	 *
	 * @example
	 * show(activity)
	 */
	const show = (activity: Activity) => {
		const index = groups()[activity.status].findIndex(
			(item) => item.id === activity.id,
		);
		const row = Math.floor(order().indexOf(activity.status) / columns());
		searching.set(false);
		outer?.scrollTo({ y: row * (height() + 16), animated: !reduceMotion() });
		lists[activity.status]?.scrollToIndex({ index, animated: !reduceMotion() });
	};

	Shell.onBoard((snapshot: unknown) => {
		const event = snapshot as BoardEvent;
		if ("error" in event) {
			failed.set(true);
			report(event.error);
		} else {
			activities.set(event);
		}
	});
	Storage.getItem(ORDER_KEY)
		.then((value) => {
			if (value && order() === STATUSES) order.set(restoreOrder(value));
		})
		.catch(report);
	/**
	 * Persist only the column layout so no activity titles reach storage.
	 *
	 * @example
	 * move(0, 1)
	 */
	const move = (from: number, to: number) => {
		if (from === to || to < 0 || to >= STATUSES.length) return;
		const updated = order().slice();
		updated.splice(to, 0, ...updated.splice(from, 1));
		if (!reduceMotion()) LayoutAnimation.easeInEaseOut();
		order.set(updated);
		Storage.setItem(ORDER_KEY, updated.join(",")).catch(() => {
			notify(tr("Could not save the board layout.", "无法保存看板布局。"));
		});
	};

	return (
		<View class="flex-1">
			<Header
				title={tr("Agent run board", "Agent 运行看板")}
				trailing={
					<Button
						class="rounded-md p-1 hover:bg-muted focus-visible:bg-sidebar-accent"
						accessibilityLabel={tr("Search tasks", "搜索任务")}
						onPress={() => searching.set(true)}
					>
						<Icon icon={Search} size={16} />
					</Button>
				}
			/>
			<Scroll
				class="flex-1"
				contentClass="gap-4 p-6"
				ref={(ref) => {
					outer = ref;
				}}
			>
				<If
					when={failed()}
					else={
						<Each
							of={Array.from(
								{ length: STATUSES.length / columns() },
								(_, i) => i,
							)}
						>
							{(row) => (
								<View class="flex-row gap-4" style={{ height: height() }}>
									<Each
										of={order().slice(
											row() * columns(),
											(row() + 1) * columns(),
										)}
									>
										{(status, index) => (
											<Lane
												status={status()}
												items={groups()[status()]}
												columns={columns()}
												height={height()}
												index={row() * columns() + index()}
												listRef={(ref) => {
													lists[status()] = ref;
												}}
												move={move}
											/>
										)}
									</Each>
								</View>
							)}
						</Each>
					}
				>
					<Caption
						text={tr("Activity monitor unavailable.", "无法读取 Agent 活动。")}
					/>
				</If>
			</Scroll>
			<If when={searching()}>
				<Modal
					title={tr("Search tasks", "搜索任务")}
					close={() => searching.set(false)}
				>
					<Field
						testID="board-query"
						placeholder={tr("Search tasks or agents", "搜索任务或 Agent")}
						value={query()}
						onChange={query.set}
					/>
					<View class="flex-row flex-wrap gap-2">
						<Each of={STATUSES}>
							{(status) => (
								<Button
									selected={filter() === status()}
									onPress={() =>
										filter.set(filter() === status() ? null : status())
									}
									class="rounded-md p-1 hover:bg-muted selected:bg-sidebar-accent focus-visible:bg-sidebar-accent"
								>
									<Text class="text-xs">{LANES[status()].title()}</Text>
								</Button>
							)}
						</Each>
					</View>
					<If
						when={results().length}
						else={
							<Caption text={tr("No matching tasks", "没有找到匹配的任务")} />
						}
					>
						<List
							each={results()}
							keyExtractor={(item) => item.id}
							estimatedItemSize={36}
							style={{ height: Math.min(320, results().length * 36) }}
						>
							{(item) => (
								<Button
									class="h-9 flex-row items-center gap-3 rounded-md px-2 hover:bg-muted focus-visible:bg-sidebar-accent"
									onPress={() => show(item())}
								>
									<Icon icon={AGENTS[item().agent].icon} size={16} />
									<Text class="flex-1 truncate text-sm">
										{item().title ?? tr("Untitled task", "未命名任务")}
									</Text>
									<Caption
										text={
											AGENTS[item().agent].name +
											" · " +
											LANES[item().status].title()
										}
									/>
								</Button>
							)}
						</List>
					</If>
				</Modal>
			</If>
		</View>
	);
};

export { Board };
