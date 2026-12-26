import {
	batch,
	computed,
	effect,
	resource,
	Scroll,
	signal,
	Text,
	View,
} from "nsh";
import { AlertDialog, Button, Checkbox, Input, Popover } from "nsh/base";
import { FileDialog } from "nsh/desktop";
import { Icon } from "nsh-icon";
import { Check, Plus, Puzzle, RefreshCw, Trash2 } from "nsh-icon-lucide";
import { type LibrarySkill, Skills } from "theoria-native";
import { Modal } from "../../components/ui/modal";
import {
	Action,
	Caption,
	Field,
	Header,
	Heading,
} from "../../components/ui/controls";
import { refresh, revision, Workspaces } from "../../stores/desktop";
import { report } from "../../utils/error";
import { tr } from "../../utils/i18n";
import { SkillEditor } from "./components/skill-editor";
import type { Document, Editor } from "../../types/skill";

type Panel = "add" | "create" | "git" | null;
const PAGE_SIZE = 8;

const SkillLibrary = () => {
	const spaces = Workspaces();
	const editor = signal<Editor | null>(null);
	const panel = signal<Panel>(null);
	const managing = signal<string | null>(null);
	const busy = signal(false);
	const url = signal("");
	const query = signal("");
	const filter = signal("all");
	const selected = signal<string[]>([]);
	const page = signal(0);
	const library = resource(revision, () => Skills.list(), { initialValue: [] });
	effect(() => {
		if (library.error()) report(library.error());
	});
	const labels = (): Record<string, string> => ({
		all: tr("All", "全部"),
		mounted: tr("Mounted", "已挂载"),
		git: "Git",
		platform: tr("Platform created", "平台创建"),
		local_folder: tr("File import", "文件导入"),
	});
	const rows = computed(() => {
		const needle = query().trim().toLowerCase();
		const key = filter();
		const names = labels();
		return library().filter(
			(row) =>
				(key === "all" ||
					key === row.source ||
					(key === "mounted" && row.mounts.length > 0)) &&
				[row.name, row.folder, row.description, names[row.source]].some(
					(text) => text.toLowerCase().includes(needle),
				),
		);
	});
	const pages = computed(() => Math.ceil(rows().length / PAGE_SIZE));
	const current = computed(() => Math.max(0, Math.min(page(), pages() - 1)));
	const visible = computed(() =>
		rows().slice(current() * PAGE_SIZE, (current() + 1) * PAGE_SIZE),
	);
	const managed = computed(() =>
		library().find((row) => row.id === managing()),
	);
	const toggle = (ids: string[], checked: boolean) =>
		selected.update((old) =>
			checked
				? [...new Set([...old, ...ids])]
				: old.filter((id) => !ids.includes(id)),
		);
	const change = async (job: () => Promise<void>) => {
		if (busy()) return;
		busy.set(true);
		try {
			await job();
			panel.set(null);
			url.set("");
			selected.set([]);
		} catch (error) {
			report(error);
		} finally {
			busy.set(false);
			refresh();
		}
	};
	const edit = async (id: string) => {
		const document = (await Skills.read(id)) as Document;
		if (!Object.hasOwn(document.files, "SKILL.md")) {
			report(
				tr(
					"This skill has no editable SKILL.md.",
					"此技能没有可编辑的 SKILL.md。",
				),
			);
			return;
		}
		editor.set({ id, document });
	};
	const remove = async () => {
		const result = await AlertDialog.show({
			title: tr("Remove selected skills?", "移除所选技能？"),
			actions: [
				{ id: "cancel", label: tr("Cancel", "取消"), role: "cancel" },
				{ id: "remove", label: tr("Remove", "移除"), role: "destructive" },
			],
		});
		if (result.action === "remove")
			await change(() => Skills.remove(selected()));
	};
	const folder = async () => {
		panel.set(null);
		const dir = await FileDialog.openFolder();
		if (dir) await change(() => Skills.importFolder(dir));
	};
	const selection = (ids: string[], label: string) => {
		const count = () => ids.filter((id) => selected().includes(id)).length;
		return (
			<Checkbox
				accessibilityLabel={label}
				disabled={!ids.length || busy()}
				checked={ids.length > 0 && count() === ids.length}
				indeterminate={count() > 0 && count() < ids.length}
				onChange={(e) => toggle(ids, e.checked)}
				indicatorClass="size-4 items-center justify-center rounded border border-border bg-background checked:bg-primary indeterminate:bg-primary"
				indicator={
					<If when={count() > 0}>
						<Icon icon={Check} size={12} class="text-primary-foreground" />
					</If>
				}
			/>
		);
	};
	const row = (item: LibrarySkill) => (
		<View class="flex-row items-center gap-3 px-3 py-4 border-b border-border">
			{selection([item.id], item.name)}
			<Button
				class="flex-1 flex-row gap-[14px] items-center hover:opacity-70"
				onPress={() => edit(item.id).catch(report)}
			>
				<Icon icon={Puzzle} size={20} />
				<View class="flex-1 gap-1">
					<Text class="truncate text-base font-semibold">{item.name}</Text>
					<Text class="truncate text-[13px] text-muted-foreground">
						{item.description}
					</Text>
				</View>
			</Button>
			<View class="w-[14.4%] flex-row items-center gap-1">
				<Text class="shrink text-xs text-secondary-foreground">
					{labels()[item.source]}
				</Text>
				<If when={item.source === "git"}>
					<Button
						disabled={busy()}
						accessibilityLabel={tr("Update", "更新")}
						onPress={() => change(() => Skills.updateGit(item.id))}
					>
						<Icon icon={RefreshCw} />
					</Button>
				</If>
			</View>
			<View class="w-[18.8%]">
				<Caption
					text={
						item.mounts.length
							? item.mounts.length + " " + tr("mounted", "已挂载")
							: tr("Not mounted", "未挂载")
					}
				/>
			</View>
			<View class="w-[89px]">
				<Action
					label={
						item.mounts.length ? tr("Manage", "管理") : tr("Mount", "挂载")
					}
					onPress={() => managing.set(item.id)}
				/>
			</View>
		</View>
	);
	const title = () => tr("Skills", "技能");
	return (
		<If
			when={editor()}
			else={
				<View class="flex-1">
					<Header
						title={title()}
						trailing={
							<Text class="text-xs text-accent-foreground">
								~/.theoria/skills
							</Text>
						}
					/>
					<Scroll class="flex-1">
						<View class="p-6">
							<View class="flex-row justify-between items-start gap-6">
								<View class="flex-1 gap-2">
									<Heading title={title()} />
									<Text class="text-[15px] leading-5 text-secondary-foreground">
										{tr(
											"A reusable library of capabilities. Mount a skill into one or more Workspaces when needed",
											"可复用的能力库。需要时可将技能挂载到一个或多个工作区",
										)}
									</Text>
								</View>
								<Popover
									align="end"
									offset={6}
									open={panel() === "add" || panel() === "create"}
									onOpenChange={(e) => panel.set(e.open ? "add" : null)}
									trigger={
										<Button
											disabled={busy()}
											class="h-9 flex-row items-center gap-1 rounded-[8px] bg-primary px-4 text-primary-foreground hover:opacity-85"
										>
											<Icon icon={Plus} />
											<Text class="text-sm font-medium">
												{tr("Add skill", "添加技能")}
											</Text>
										</Button>
									}
								>
									<View class="w-[224px] gap-1 rounded-xl border border-border bg-background p-2 shadow-lg">
										<If
											when={panel() === "create"}
											else={
												<View class="gap-1">
													<Action
														label={tr("Create in Theoria", "在 Theoria 中创建")}
														onPress={() => panel.set("create")}
													/>
													<Action
														label={tr(
															"Import local folder",
															"从本地文件夹导入",
														)}
														onPress={() => folder().catch(report)}
													/>
													<Action
														label={tr("Import from Git", "从 Git 链接导入")}
														onPress={() => panel.set("git")}
													/>
												</View>
											}
										>
											<Action
												label={tr("Simple creation", "简单创建")}
												onPress={() =>
													batch(() => {
														panel.set(null);
														editor.set({});
													})
												}
											/>
											<Action
												label={tr("Create in editor", "编辑器创建")}
												onPress={() =>
													batch(() => {
														panel.set(null);
														editor.set({
															document: {
																files: {
																	"SKILL.md":
																		"---\nname: \ndescription: \n---\n",
																},
																directories: [],
																retainedFiles: {},
															},
														});
													})
												}
											/>
										</If>
									</View>
								</Popover>
							</View>
							<Input
								class="mt-[18px] h-10 max-w-[520px] rounded-lg border border-border px-[14px] text-sm text-foreground placeholder:text-accent-foreground focus:border-primary"
								placeholder={tr(
									"Search by name, source, or capability",
									"按名称、来源或能力搜索",
								)}
								value={query()}
								onChange={(e) => {
									query.set(e.value);
									page.set(0);
								}}
							/>
							<View class="mt-4 flex-row flex-wrap gap-2">
								{Object.entries(labels()).map(([key, label]) => (
									<Button
										class="h-8 justify-center rounded-full border px-3 hover:opacity-80"
										classList={{
											"border-primary bg-primary text-primary-foreground":
												key === filter(),
											"border-border text-secondary-foreground":
												key !== filter(),
										}}
										onPress={() => {
											filter.set(key);
											page.set(0);
										}}
									>
										<Text class="text-[13px] font-medium">{label}</Text>
									</Button>
								))}
							</View>
							<View
								testID="skills-table"
								class="mt-[22px] rounded-[20px] bg-table-surface p-1"
							>
								<View class="h-8 flex-row items-center gap-3 px-3 text-secondary-foreground">
									{selection(
										visible().map((item) => item.id),
										tr("Select page", "全选本页"),
									)}
									<Text class="flex-1 text-xs">{tr("Skill", "技能")}</Text>
									<Text class="w-[14.4%] text-xs">{tr("Source", "来源")}</Text>
									<Text class="w-[18.8%] text-xs">
										{tr("Workspaces", "工作区")}
									</Text>
									<Button
										class="w-[89px] items-end disabled:opacity-30"
										disabled={!selected().length || busy()}
										accessibilityLabel={tr(
											"Remove selected skills",
											"移除所选技能",
										)}
										onPress={() => remove().catch(report)}
									>
										<Icon icon={Trash2} />
									</Button>
								</View>
								<View class="overflow-hidden rounded-[16px] bg-background">
									<If when={visible().length === 0}>
										<View class="h-24 justify-center items-center">
											<Caption
												text={
													library.loading()
														? tr("Loading…", "加载中…")
														: tr("No matching skills", "没有匹配的技能")
												}
											/>
										</View>
									</If>
									{visible().map(row)}
								</View>
							</View>
							<If when={pages() > 1}>
								<View class="mt-4 flex-row justify-end gap-2 items-center">
									<Action
										label={tr("Previous", "上一页")}
										disabled={!current()}
										onPress={() => page.set(current() - 1)}
									/>
									<Caption text={String(current() + 1) + " / " + pages()} />
									<Action
										label={tr("Next", "下一页")}
										disabled={current() + 1 >= pages()}
										onPress={() => page.set(current() + 1)}
									/>
								</View>
							</If>
						</View>
					</Scroll>
					<If when={panel() === "git"}>
						<Modal
							title={tr("Import from Git", "从 Git 链接导入")}
							busy={busy()}
							close={() => panel.set(null)}
						>
							<Field
								value={url()}
								onChange={url.set}
								placeholder={tr("Git repository URL", "Git 仓库地址")}
							/>
							<Action
								label={tr("Import", "导入")}
								primary
								disabled={busy() || !url().trim()}
								onPress={() => change(() => Skills.importGit(url()))}
							/>
						</Modal>
					</If>
					<If when={managed()}>
						{(skill) => (
							<Modal
								title={skill().name}
								busy={busy()}
								close={() => managing.set(null)}
							>
								<Scroll class="max-h-[320px]">
									<If when={!spaces().length}>
										<Caption
											text={tr("Create a workspace first.", "请先创建工作区")}
										/>
									</If>
									{spaces().map((space) => (
										<View class="flex-row items-center justify-between py-2">
											<Text class="flex-1 truncate text-sm">{space.name}</Text>
											<Action
												disabled={busy()}
												label={
													skill().mounts.includes(space.id)
														? tr("Unmount", "取消挂载")
														: tr("Mount", "挂载")
												}
												onPress={() =>
													change(() =>
														Skills.setMount(
															space.id,
															skill().id,
															!skill().mounts.includes(space.id),
														),
													)
												}
											/>
										</View>
									))}
								</Scroll>
								<Action
									label={tr("Done", "完成")}
									onPress={() => managing.set(null)}
								/>
							</Modal>
						)}
					</If>
				</View>
			}
		>
			{(draft) => (
				<SkillEditor draft={draft()} close={() => editor.set(null)} />
			)}
		</If>
	);
};

export { SkillLibrary };
