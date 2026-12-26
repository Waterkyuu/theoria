import {
	batch,
	computed,
	effect,
	type JSX,
	LayoutAnimation,
	reduceMotion,
	resource,
	Scroll,
	signal,
	type Signal,
	Text,
	View,
} from "nsh";
import { Button, Menu, MenuItem } from "nsh/base";
import { Icon } from "nsh-icon";
import {
	ChartColumn,
	ChevronDown,
	ChevronRight,
	Columns3,
	Ellipsis,
	Folder,
	FolderOpen,
	PanelLeft,
	Pin,
	PinOff,
	Plus,
	Puzzle,
	Settings,
	SquarePen,
	Target,
	Terminal,
	Trash2,
} from "nsh-icon-lucide";
import { Shell as Native } from "theoria-native";
import {
	collapsed,
	go,
	page,
	refresh,
	revision,
	Workspaces,
	workspace,
} from "../stores/desktop";
import { type Mount, type Page, type Workspace } from "../types/navigation";
import { report } from "../utils/error";
import { tr } from "../utils/i18n";
import { WorkspaceDialog, type Edit } from "./workspace-dialog";
import type { Status } from "../types/work";

type Task = {
	/**
	 * Stable task identifier for navigation and edits.
	 */
	id: string;
	/**
	 * User-visible title in the sidebar.
	 */
	title: string;
	/**
	 * Determines the task detail screen.
	 */
	kind: "work" | "benchmark";
	/**
	 * Null for personal tasks in Recent.
	 */
	workspaceId: string | null;
	/**
	 * Active benchmark tasks cannot be deleted.
	 */
	status: Status;
	/**
	 * Display a pin even when the pointer leaves the item.
	 */
	pinned: boolean;
};

type NamedMount = Mount & {
	/**
	 * Name of the mounted benchmark at the pinned version.
	 */
	name: string;
};

type NavProps = {
	/**
	 * Top-level destination.
	 */
	name: Exclude<Page["name"], "work" | "benchmark">;
	/**
	 * Native icon from the shared Lucide set.
	 */
	icon: string;
	/**
	 * Visible localized name.
	 */
	label: string;
};

type SectionProps = {
	/**
	 * Sidebar section heading.
	 */
	label: string;
	/**
	 * Parent-owned disclosure state.
	 */
	open: Signal<boolean>;
	/**
	 * Accessible name of the adjacent plus action.
	 */
	addLabel: string;
	/**
	 * Start the matching creation flow.
	 */
	add: () => void;
};

type GroupProps = Pick<NavProps, "label" | "icon"> & {
	/**
	 * Number of items available before expansion.
	 */
	count: number;
	/**
	 * Expand task groups when a workspace is first shown.
	 */
	expanded?: boolean;
	/**
	 * Rows scoped to the current workspace.
	 */
	children: JSX.Element;
};

type ActionsProps = {
	/**
	 * Subject of the menu.
	 */
	item: Workspace | Task;
	/**
	 * Reveal secondary controls while the row is hovered.
	 */
	visible: boolean;
};

const edit = signal<Edit | null>(null);

/**
 * Change scope and route together so the composer never sees the previous workspace.
 *
 * @example
 * compose(workspaceId)
 */
const compose = (id: string | null = null) => {
	batch(() => {
		workspace.set(id);
		go({ name: "compose" });
	});
};

/**
 * Keep navigation mounted so collapsing preserves folder disclosure and task drafts.
 */
const ToggleSidebar = () => {
	return (
		<Button
			accessibilityLabel={
				collapsed()
					? tr("Expand sidebar", "展开侧边栏")
					: tr("Collapse sidebar", "收起侧边栏")
			}
			onPress={() => {
				if (!reduceMotion()) LayoutAnimation.easeInEaseOut();
				collapsed.update((v) => !v);
			}}
			class="rounded-sm text-accent-foreground hover:bg-sidebar-accent focus-visible:bg-sidebar-accent transition duration-150 motion-reduce:transition-none active:opacity-70"
		>
			<Icon icon={PanelLeft} size={16} />
		</Button>
	);
};

/**
 * Personal work details keep New Task highlighted until the user switches context.
 *
 * @example
 * <Nav name="board" icon={Columns3} label="Run board" />
 */
const Nav = (props: NavProps) => {
	const active = computed(() =>
		props.name === "compose"
			? workspace() === null &&
				(page().name === "compose" || page().name === "work")
			: page().name === props.name,
	);
	return (
		<Button
			onPress={() =>
				props.name === "compose" ? compose() : go({ name: props.name })
			}
			class="h-9 flex-row items-center gap-2 rounded-[8px] px-2 hover:bg-sidebar-accent focus-visible:bg-sidebar-accent transition duration-150 motion-reduce:transition-none active:opacity-70"
			classList={{ "bg-sidebar-accent": active() }}
		>
			<Icon icon={props.icon} size={16} />
			<Text
				class="flex-1 truncate"
				classList={{
					"text-sm": props.name === "settings",
					"text-[16px]": props.name !== "settings",
					"font-medium": active(),
				}}
			>
				{props.label}
			</Text>
		</Button>
	);
};

/**
 * Keep creation reachable even while the corresponding section is closed.
 *
 * @example
 * <Section open={recent} label="Recent" addLabel="New Task" add={() => compose()} />
 */
const Section = (props: SectionProps) => {
	return (
		<View class="h-[34px] flex-row items-center justify-between text-accent-foreground">
			<Button
				class="flex-row items-center gap-1 hover:text-foreground"
				onPress={() => props.open.update((open) => !open)}
			>
				<Text class="text-[15px] font-semibold">{props.label}</Text>
				<Icon icon={props.open() ? ChevronDown : ChevronRight} size={16} />
			</Button>
			<Button
				accessibilityLabel={props.addLabel}
				class="rounded-sm hover:text-foreground"
				onPress={props.add}
			>
				<Icon icon={Plus} size={16} />
			</Button>
		</View>
	);
};

/**
 * Share the workspace registry with the composer and pickers across page changes.
 *
 * @example
 * <Shell><Compose /></Shell>
 */
const Shell = (props: {
	/**
	 * Routed content remains mounted when the sidebar collapses.
	 */
	children: JSX.Element;
}) => {
	const folders = signal(true);
	const recent = signal(true);
	const roots = resource(
		revision,
		async () => (await Native.workspaces()) as Workspace[],
		{ initialValue: [] },
	);
	const history = resource(
		revision,
		async () => (await Native.tasks(null)) as Task[],
	);
	effect(() => {
		if (roots.error()) report(roots.error());
	});
	effect(() => {
		if (history.error()) report(history.error());
	});

	return (
		<View class="flex-1 flex-row bg-background text-foreground">
			<View
				testID="sidebar"
				class="w-[287px] shrink-0 border-r border-sidebar-border bg-sidebar"
				classList={{ hidden: collapsed() }}
			>
				<Scroll class="flex-1" contentClass="px-[14px]">
					<View
						desktop={{ windowDrag: true }}
						class="h-11 flex-row items-center justify-end"
					>
						<ToggleSidebar />
					</View>
					<View class="h-[38px] items-start justify-center">
						<Button onPress={() => compose()}>
							<Text
								style={{ fontFamily: "Georgia" }}
								class="text-[20px] font-bold"
							>
								theoria
							</Text>
						</Button>
					</View>
					<View class="mt-[9px] gap-1">
						<Nav
							name="compose"
							icon={Target}
							label={tr("New Task", "新任务")}
						/>
						<Nav
							name="agents"
							icon={Terminal}
							label={tr("Agent access", "Agent 接入")}
						/>
						<Nav
							name="skills"
							icon={Puzzle}
							label={tr("Skill Library", "技能库")}
						/>
						<Nav
							name="benchmarks"
							icon={ChartColumn}
							label={tr("Benchmark", "基准测试")}
						/>
						<Nav
							name="board"
							icon={Columns3}
							label={tr("Run board", "运行看板")}
						/>
					</View>
					<View class="mt-4">
						<Section
							label={tr("WORKSPACES", "工作区")}
							open={folders}
							addLabel={tr("Add workspace", "添加工作区")}
							add={() => edit.set({ type: "create" })}
						/>
						<If when={folders()}>
							<Each of={roots()} key={(w) => w.id}>
								{(space) => <WorkspaceRow space={space()} />}
							</Each>
						</If>
						<Section
							label={tr("Recent", "最近")}
							open={recent}
							addLabel={tr("Recent New Task", "最近 新任务")}
							add={() => compose()}
						/>
						<If when={recent()}>
							<Each of={history()} key={(t) => t.id}>
								{(task) => <TaskRow task={task()} />}
							</Each>
						</If>
					</View>
				</Scroll>
				<View class="px-[18px] pb-[11px] pt-1">
					<Nav
						name="settings"
						icon={Settings}
						label={tr("App settings", "应用设置")}
					/>
				</View>
			</View>
			<Workspaces.Provider value={roots}>{props.children}</Workspaces.Provider>
			<If when={collapsed()}>
				<View class="absolute left-[96px] top-[14px] z-10">
					<ToggleSidebar />
				</View>
			</If>
			<If when={edit()}>
				{(change) => (
					<WorkspaceDialog
						edit={change()}
						close={() => edit.set(null)}
						compose={compose}
					/>
				)}
			</If>
		</View>
	);
};

/**
 * Reopening the selected workspace toggles the tree without resetting its composer.
 *
 * @example
 * <WorkspaceRow space={space()} />
 */
const WorkspaceRow = (props: {
	/**
	 * Registration providing the workspace tree and actions.
	 */
	space: Workspace;
}) => {
	const open = signal(true);
	const hover = signal(false);
	const active = computed(() => workspace() === props.space.id);
	/**
	 * Apply navigation only after the row has received a deliberate press.
	 */
	const select = () => {
		if (active() && page().name === "compose") {
			open.update((v) => !v);
		} else {
			open.set(true);
			compose(props.space.id);
		}
	};
	return (
		<View>
			<View
				class="h-8 flex-row items-center gap-2 rounded-[8px] pr-2 hover:bg-sidebar-accent focus-visible:bg-sidebar-accent transition duration-150 motion-reduce:transition-none active:opacity-70"
				classList={{ "bg-sidebar-accent": active() }}
				onMouseEnter={() => hover.set(true)}
				onMouseLeave={() => hover.set(false)}
			>
				<Button
					class="h-full min-w-0 flex-1 flex-row items-center gap-2 px-2"
					onPress={select}
				>
					<Icon icon={open() ? FolderOpen : Folder} size={16} />
					<Text class="flex-1 truncate text-[16px]">{props.space.name}</Text>
				</Button>
				<Button
					class="text-muted-foreground hover:text-foreground"
					classList={{ "opacity-0 focus-visible:opacity-100": !hover() }}
					accessibilityLabel={props.space.name + " " + tr("New Task", "新任务")}
					onPress={() => compose(props.space.id)}
				>
					<Icon icon={Plus} size={16} />
				</Button>
				<Actions item={props.space} visible={hover()} />
			</View>
			<If when={open()}>
				<WorkspaceTree id={props.space.id} />
			</If>
		</View>
	);
};

/**
 * Disclose tasks by default, keeping mounted resources within reach by count.
 *
 * @example
 * <Group label="Tasks" count={1} icon={Target}><TaskRow task={task()} /></Group>
 */
const Group = (props: GroupProps) => {
	const open = signal(!!props.expanded);
	return (
		<View>
			<Button
				onPress={() => open.update((v) => !v)}
				class="h-8 flex-row items-center gap-2 rounded-[8px] pl-6 pr-2 hover:bg-sidebar-accent focus-visible:bg-sidebar-accent transition duration-150 motion-reduce:transition-none active:opacity-70"
			>
				<Icon icon={props.icon} size={16} />
				<Text class="flex-1 text-[16px]">{props.label}</Text>
				<Text class="text-xs text-muted-foreground">{props.count}</Text>
			</Button>
			<If when={open()}>{props.children}</If>
		</View>
	);
};

/**
 * Fetch each collection separately so a missing local skill does not hide tasks.
 *
 * @example
 * <WorkspaceTree id={space.id} />
 */
const WorkspaceTree = (props: {
	/**
	 * Current workspace identifier for each scoped request.
	 */
	id: string;
}) => {
	const tasks = resource(
		revision,
		async () => (await Native.tasks(props.id)) as Task[],
	);
	const skills = resource(revision, (): Promise<string[]> =>
		Native.skills(props.id),
	);
	const mounts = resource(revision, async (_, { signal }) => {
		const rows: NamedMount[] = [];
		for (let page = 0; !signal.aborted; page++) {
			const chunk = (await Native.mounts(props.id, page)) as NamedMount[];
			rows.push(...chunk);
			if (chunk.length < 30) break;
		}
		return rows;
	});
	for (const data of [tasks, skills, mounts]) {
		effect(() => {
			if (data.error()) report(data.error());
		});
	}
	/**
	 * Select the owning workspace before opening a specific mounted version.
	 *
	 * @example
	 * navigate(mount)
	 */
	const navigate = (mount?: Mount) => {
		batch(() => {
			workspace.set(props.id);
			go(mount ? { name: "benchmarks", mount } : { name: "skills" });
		});
	};
	return (
		<View>
			<Group
				label={tr("Tasks", "任务")}
				icon={Target}
				count={tasks()?.length ?? 0}
				expanded
			>
				<Each of={tasks()} key={(task) => task.id}>
					{(task) => <TaskRow task={task()} />}
				</Each>
			</Group>
			<Group
				label={tr("Benchmarks", "基准测试")}
				icon={Columns3}
				count={mounts()?.length ?? 0}
			>
				<Each of={mounts()} key={(m) => m.id}>
					{(mount) => (
						<Button
							class="h-8 justify-center rounded-[8px] pl-12 pr-2 hover:bg-sidebar-accent focus-visible:bg-sidebar-accent transition duration-150 motion-reduce:transition-none active:opacity-70"
							onPress={() => navigate(mount())}
						>
							<Text class="truncate">{mount().name}</Text>
						</Button>
					)}
				</Each>
			</Group>
			<Group
				label={tr("Mounted skills", "已挂载技能")}
				icon={Puzzle}
				count={skills()?.length ?? 0}
			>
				<Each of={skills()}>
					{(name) => (
						<Button
							class="h-8 justify-center rounded-[8px] pl-12 pr-2 hover:bg-sidebar-accent focus-visible:bg-sidebar-accent transition duration-150 motion-reduce:transition-none active:opacity-70"
							onPress={() => navigate()}
						>
							<Text class="truncate">{name()}</Text>
						</Button>
					)}
				</Each>
			</Group>
		</View>
	);
};

/**
 * Restore the original task scope so follow-up actions target its workspace.
 *
 * @example
 * <TaskRow task={task()} />
 */
const TaskRow = (props: {
	/**
	 * Task in the current group or personal history.
	 */
	task: Task;
}) => {
	const hover = signal(false);
	/**
	 * Apply navigation only after the row has received a deliberate press.
	 */
	const select = () => {
		batch(() => {
			workspace.set(props.task.workspaceId);
			go({ name: props.task.kind, id: props.task.id });
		});
	};
	return (
		<View
			class="h-8 flex-row items-center rounded-[8px] pr-2 hover:bg-sidebar-accent focus-visible:bg-sidebar-accent transition duration-150 motion-reduce:transition-none active:opacity-70"
			classList={{ "bg-sidebar-accent": page().id === props.task.id }}
			onMouseEnter={() => hover.set(true)}
			onMouseLeave={() => hover.set(false)}
		>
			<Button
				class="h-full min-w-0 flex-1 justify-center"
				classList={{
					"pl-12": !!props.task.workspaceId,
					"pl-2": !props.task.workspaceId,
				}}
				onPress={select}
			>
				<Text class="truncate text-[16px] font-medium">{props.task.title}</Text>
			</Button>
			<Actions item={props.task} visible={hover()} />
		</View>
	);
};

/**
 * Use native menu focus and dismissal for both task and workspace commands.
 *
 * @example
 * <Actions item={space} visible={hover()} />
 */
const Actions = (props: ActionsProps) => {
	const open = signal(false);
	const space = computed(() => "sourceKind" in props.item);
	const name = computed(() =>
		"name" in props.item ? props.item.name : props.item.title,
	);
	const pinned = computed(() =>
		"pinned" in props.item ? props.item.pinned : props.item.pinnedAtMs !== null,
	);
	const removable = computed(
		() =>
			!("kind" in props.item) ||
			props.item.kind === "work" ||
			["completed", "failed", "stopped"].includes(props.item.status),
	);
	/**
	 * Capture the selected item before the menu is dismissed.
	 *
	 * @example
	 * change("rename")
	 */
	const change = (type: "rename" | "remove") => {
		open.set(false);
		edit.set({
			type,
			id: props.item.id,
			name: name(),
			kind: "sourceKind" in props.item ? props.item.sourceKind : "task",
		});
	};
	/**
	 * Use persisted pin ordering when the action completes.
	 */
	const pin = () => {
		open.set(false);
		const call = space()
			? Native.pinWorkspace(props.item.id, !pinned())
			: Native.pinTask(props.item.id, !pinned());
		call.then(refresh).catch(report);
	};
	return (
		<Menu
			open={open()}
			onOpenChange={({ open: value }) => open.set(value)}
			popupClass="w-[188px] rounded-xl border border-border bg-background p-1 text-foreground shadow-lg"
			align="end"
			offset={4}
			trigger={
				<Button
					class="text-muted-foreground hover:text-foreground"
					classList={{
						"opacity-0 focus-visible:opacity-100":
							!props.visible && !open() && !pinned(),
					}}
					accessibilityLabel={tr("More actions for", "更多操作") + " " + name()}
				>
					<Icon icon={pinned() ? Pin : Ellipsis} size={16} />
				</Button>
			}
		>
			<MenuItem
				class="h-[34px] flex-row items-center gap-2 rounded-md px-2 hover:bg-muted focus:bg-muted"
				onSelect={pin}
			>
				<Icon icon={pinned() ? PinOff : Pin} size={16} />
				<Text class="text-sm">
					{pinned() ? tr("Unpin", "取消置顶") : tr("Pin", "置顶")}
				</Text>
			</MenuItem>
			<MenuItem
				class="h-[34px] flex-row items-center gap-2 rounded-md px-2 hover:bg-muted focus:bg-muted"
				onSelect={() => change("rename")}
			>
				<Icon icon={SquarePen} size={16} />
				<Text class="text-sm">{tr("Rename", "重命名")}</Text>
			</MenuItem>
			<If when={space()}>
				<MenuItem
					class="h-[34px] flex-row items-center gap-2 rounded-md px-2 hover:bg-muted focus:bg-muted"
					onSelect={() => {
						open.set(false);
						Native.openWorkspace(props.item.id).catch(report);
					}}
				>
					<Icon icon={FolderOpen} size={16} />
					<Text class="text-sm">{tr("Open folder", "打开文件夹")}</Text>
				</MenuItem>
			</If>
			<If when={removable()}>
				<MenuItem
					class="h-[34px] flex-row items-center gap-2 rounded-md px-2 text-destructive hover:bg-muted focus:bg-muted"
					onSelect={() => change("remove")}
				>
					<Icon icon={Trash2} size={16} />
					<Text class="text-sm">
						{space() ? tr("Remove", "移除") : tr("Delete", "删除")}
					</Text>
				</MenuItem>
			</If>
		</Menu>
	);
};

export { Shell };
