import { useQuery } from "~/hooks/use-query";
import { skillLibrary } from "~/queries/skill";
import { batch, computed, Scroll, signal, Text, View } from "nsh";
import {
	AlertDialog,
	Button,
	Checkbox,
	Input,
	Pagination,
	Popover,
	Radio,
	RadioGroup,
} from "nsh/base";
import { FileDialog } from "nsh/desktop";
import { Icon } from "nsh-icon";
import { Check, Plus, Puzzle, RefreshCw, Trash2 } from "nsh-icon-lucide";
import { type LibrarySkill, Skills } from "theoria-native";
import { Modal } from "~/components/ui/modal";
import {
	Action,
	Caption,
	Field,
	Header,
	Heading,
} from "~/components/ui/controls";
import { refresh, Workspaces } from "~/stores/desktop";
import { report } from "~/utils/error";
import { t } from "nsh/i18n";
import { SkillEditor } from "./components/skill-editor";
import type { Editor } from "~/types/skill";

type Panel = "add" | "create" | "git" | null;
const PAGE_SIZE = 8;

const SkillLibrary = () => {
	const spaces = Workspaces();
	const editor = signal<Editor | null>(null);
	const panel = signal<Panel>(null);
	const managing = signal<string | null>(null);
	const pending = signal<"git" | "other" | null>(null);
	const busy = computed(() => pending() !== null);
	const url = signal("");
	const query = signal("");
	const filter = signal("all");
	const selected = signal<string[]>([]);
	const page = signal(0);
	const library = useQuery(skillLibrary);
	const labels = (): Record<string, string> => ({
		all: t("skills.all"),
		mounted: t("skills.mounted"),
		git: "Git",
		platform: t("skills.platform"),
		local_folder: t("skills.local"),
	});
	const rows = computed(() => {
		const needle = query().trim().toLowerCase();
		const key = filter();
		const names = labels();
		return (library().data ?? []).filter(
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
		library().data?.find((row) => row.id === managing()),
	);
	const toggle = (ids: string[], checked: boolean) =>
		selected.update((old) =>
			checked
				? [...new Set([...old, ...ids])]
				: old.filter((id) => !ids.includes(id)),
		);
	/**
	 * Serialize library writes and expose cancellation while a Git clone is active.
	 *
	 * @example
	 * await change(() => Skills.importGit(url()), "git");
	 */
	const change = async (
		job: () => Promise<void>,
		operation: "git" | "other" = "other",
	) => {
		if (busy()) return;
		pending.set(operation);
		try {
			await job();
			panel.set(null);
			url.set("");
			selected.set([]);
		} catch (error) {
			report(error);
		} finally {
			pending.set(null);
			refresh();
		}
	};
	const edit = async (id: string) => {
		const document = await Skills.read(id);
		if (!Object.hasOwn(document.files, "SKILL.md")) {
			report(t("skills.missingManifest"));
			return;
		}
		editor.set({ id, document });
	};
	const remove = async () => {
		const result = await AlertDialog.show({
			title: t("skills.removeConfirmation"),
			actions: [
				{ id: "cancel", label: t("common.cancel"), role: "cancel" },
				{ id: "remove", label: t("common.remove"), role: "destructive" },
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
						accessibilityLabel={t("skills.update")}
						onPress={() => change(() => Skills.updateGit(item.id), "git")}
					>
						<Icon icon={RefreshCw} />
					</Button>
				</If>
			</View>
			<View class="w-[18.8%]">
				<Caption
					text={
						item.mounts.length
							? t("skills.mountCount", { count: item.mounts.length })
							: t("skills.notMounted")
					}
				/>
			</View>
			<View class="w-[89px]">
				<Action
					label={item.mounts.length ? t("skills.manage") : t("catalog.mount")}
					onPress={() => managing.set(item.id)}
				/>
			</View>
		</View>
	);
	const title = () => t("skills.title");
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
										{t("skills.description")}
									</Text>
								</View>
								<If when={pending() === "git" && panel() !== "git"}>
									<Action
										label={t("common.cancel")}
										onPress={() => Skills.cancelGit().catch(report)}
									/>
								</If>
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
											<Text class="text-sm font-medium">{t("skills.add")}</Text>
										</Button>
									}
								>
									<View class="w-[224px] gap-1 rounded-xl border border-border bg-background p-2 shadow-lg">
										<If
											when={panel() === "create"}
											else={
												<View class="gap-1">
													<Action
														label={t("skills.createInApp")}
														onPress={() => panel.set("create")}
													/>
													<Action
														label={t("skills.importFolder")}
														onPress={() => folder().catch(report)}
													/>
													<Action
														label={t("skills.importGit")}
														onPress={() => panel.set("git")}
													/>
												</View>
											}
										>
											<Action
												label={t("skills.simple")}
												onPress={() =>
													batch(() => {
														panel.set(null);
														editor.set({});
													})
												}
											/>
											<Action
												label={t("skills.createInEditor")}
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
								placeholder={t("skills.search")}
								value={query()}
								onChange={(e) => {
									query.set(e.value);
									page.set(0);
								}}
							/>
							<RadioGroup
								axis="horizontal"
								accessibilityLabel={t("skills.source")}
								class="mt-4 flex-row flex-wrap gap-2"
							>
								{Object.entries(labels()).map(([key, label]) => (
									<Radio
										checked={filter() === key}
										accessibilityLabel={label}
										class="h-8 justify-center rounded-full border px-3 hover:opacity-80"
										classList={{
											"border-primary bg-primary text-primary-foreground":
												key === filter(),
											"border-border text-secondary-foreground":
												key !== filter(),
										}}
										onChange={() => {
											filter.set(key);
											page.set(0);
										}}
									>
										<Text class="text-[13px] font-medium">{label}</Text>
									</Radio>
								))}
							</RadioGroup>
							<View
								testID="skills-table"
								class="mt-[22px] rounded-[20px] bg-table-surface p-1"
							>
								<View class="h-8 flex-row items-center gap-3 px-3 text-secondary-foreground">
									{selection(
										visible().map((item) => item.id),
										t("skills.selectPage"),
									)}
									<Text class="flex-1 text-xs">{t("skills.skill")}</Text>
									<Text class="w-[14.4%] text-xs">{t("skills.source")}</Text>
									<Text class="w-[18.8%] text-xs">
										{t("skills.workspaces")}
									</Text>
									<Button
										class="w-[89px] items-end disabled:opacity-30"
										disabled={!selected().length || busy()}
										accessibilityLabel={t("skills.removeSelected")}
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
													library().isPending
														? t("common.loading")
														: t("skills.empty")
												}
											/>
										</View>
									</If>
									{visible().map(row)}
								</View>
							</View>
							<If when={pages() > 1}>
								<Pagination
									compact
									page={current() + 1}
									totalPages={pages()}
									accessibilityLabel={t("skills.title")}
									previousAccessibilityLabel={t("common.previous")}
									nextAccessibilityLabel={t("common.next")}
									class="mt-4 justify-end gap-2 items-center"
									itemClass="rounded-md border border-border px-3 py-2 text-sm text-foreground hover:bg-muted disabled:opacity-40"
									onChange={(event) => page.set(event.page - 1)}
								>
									<Caption text={String(current() + 1) + " / " + pages()} />
								</Pagination>
							</If>
						</View>
					</Scroll>
					<If when={panel() === "git"}>
						<Modal
							title={t("skills.importGit")}
							busy={busy()}
							close={() => panel.set(null)}
						>
							<Field
								testID="skill-repository"
								value={url()}
								onChange={url.set}
								placeholder={t("skills.repository")}
							/>
							<If
								when={pending() === "git"}
								else={
									<Action
										label={t("skills.import")}
										primary
										disabled={busy() || !url().trim()}
										onPress={() => change(() => Skills.importGit(url()), "git")}
									/>
								}
							>
								<Action
									label={t("common.cancel")}
									onPress={() => Skills.cancelGit().catch(report)}
								/>
							</If>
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
										<Caption text={t("skills.noWorkspaces")} />
									</If>
									{spaces().map((space) => (
										<View class="flex-row items-center justify-between py-2">
											<Text class="flex-1 truncate text-sm">{space.name}</Text>
											<Action
												disabled={busy()}
												label={
													skill().mounts.includes(space.id)
														? t("benchmark.unmount")
														: t("catalog.mount")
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
									label={t("skills.done")}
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
