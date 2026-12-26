import {
	batch,
	linkedSignal,
	resource,
	Scroll,
	signal,
	Text,
	View,
	windowSize,
} from "nsh";
import { Button, Input, Menu, MenuItem, Popover, Select } from "nsh/base";
import { Icon } from "nsh-icon";
import {
	ArrowDownUp,
	Check,
	ListChecks,
	Plus,
	Search,
	Tag as TagIcon,
	UserSearch,
} from "nsh-icon-lucide";
import { Benchmarks } from "theoria-native";
import {
	Action,
	Caption,
	Field,
	Header,
	Heading,
} from "../../../components/ui/controls";
import { revision } from "../../../stores/desktop";
import { tr } from "../../../utils/i18n";
import { useOperation, useQuery } from "../../../hooks/use-benchmark";
import {
	type PageProps,
	type Detail,
	type Summary,
	type Tag,
} from "../../../types/benchmark";
import { tagIcon } from "./fields";

type FilterProps = {
	/**
	 * Lucide glyph for this filter.
	 */
	icon: string;
	/**
	 * Current selection on the trigger.
	 */
	label: string;
	/**
	 * Accessible name of the filter.
	 */
	title: string;
	/**
	 * Choices in service sort order.
	 */
	options: string[];
	/**
	 * Active choice index.
	 */
	active: number;
	/**
	 * Apply a new filter.
	 */
	choose: (index: number) => void;
};

/**
 * Use the native select for keyboard navigation and value announcements.
 */
const Filter = (props: FilterProps) => {
	return (
		<Select
			value={String(props.active)}
			accessibilityLabel={props.title}
			offset={6}
			align="start"
			items={props.options.map((title, i) => ({ title, value: String(i) }))}
			onChange={(event) => props.choose(Number(event.value))}
			popupClass="bg-background border border-border rounded-xl p-2 shadow-lg"
			itemClass="h-9 px-3 rounded-lg text-sm text-foreground hover:bg-muted active:bg-muted"
			trigger={
				<View class="min-w-[100px] h-8 px-2.5 flex-row gap-1.5 items-center justify-center rounded-full border border-border hover:bg-muted">
					<Icon icon={props.icon} />
					<Text class="text-sm font-medium text-foreground">{props.label}</Text>
				</View>
			}
		/>
	);
};

/**
 * Keep filters and loaded pages scoped to the open catalog.
 */
const Catalog = (props: PageProps) => {
	const tags = useQuery<Tag[]>(() => Benchmarks.tags());
	const selected = signal<string[]>([]);
	const tagQuery = signal("");
	const search = signal("");
	const order = signal(0);
	const author = signal(0);
	const sorts = ["newest", "updated", "oldest", "alphabetical"];
	const sortNames = () => [
		tr("Newest", "最新创建"),
		tr("Recently updated", "最近更新"),
		tr("Oldest", "最早创建"),
		tr("Alphabetical", "名称排序"),
	];
	const authors = [null, "platform", "myself"];
	const authorNames = () => [
		tr("All authors", "全部作者"),
		tr("Platform", "平台"),
		tr("MySelf", "本人"),
	];
	const clear = () =>
		batch(() => {
			search.set("");
			selected.set([]);
			author.set(0);
		});
	const all = () => !selected().length && !author() && !search();
	// Changing a filter starts a new cursor. Only a successful page can advance it.
	const cursor = linkedSignal(() => ({
		revision: revision(),
		query: search(),
		ids: selected(),
		by: authors[author()],
		sort: sorts[order()],
		page: 0,
		rows: [] as Summary[],
	}));
	const result = resource(cursor, async (request) => {
		const { query, ids, by, sort, page } = request;
		const items = (await Benchmarks.list(
			query,
			ids,
			by,
			sort,
			page,
		)) as Summary[];
		return {
			request,
			rows: request.rows.concat(items),
			more: items.length === 30,
		};
	});
	const rows = () =>
		result()?.request === cursor() ? result()!.rows : cursor().rows;
	const next = () =>
		cursor.update((request) => ({
			...request,
			page: request.page + 1,
			rows: rows(),
		}));
	const opening = useOperation();
	function card(row: Summary) {
		const tag = tags()?.find((item) => item.id === row.tagId);
		return (
			<View class="flex-1 gap-4 rounded-xl border border-border bg-background p-6">
				<Button
					class="gap-4"
					onPress={() =>
						opening.run(
							() => Benchmarks.detail(row.id, null),
							(data) =>
								props.navigate({ name: "overview", detail: data as Detail }),
						)
					}
				>
					<View class="flex-row justify-between items-center">
						<Icon icon={ListChecks} size={20} />
						{tag && (
							<View class="flex-row items-center gap-1.5 rounded-full border border-border px-2.5 py-1.5">
								<Icon icon={tagIcon(tag.icon)} />
								<Text class="text-xs text-foreground">{tag.name}</Text>
							</View>
						)}
					</View>
					<Text class="text-lg font-semibold text-foreground">{row.name}</Text>
					<Text
						class="min-h-10 text-sm text-foreground"
						style={{ numberOfLines: 2 }}
					>
						{row.description}
					</Text>
					<Caption
						text={
							row.caseCount +
							tr(" cases · Automatic checks", " 个用例 · 自动校验")
						}
					/>
				</Button>
				<Button
					class="self-start flex-row items-center justify-center gap-2 h-9 min-w-28 rounded-lg border border-border hover:bg-muted"
					onPress={() => props.navigate({ name: "mount", summary: row })}
				>
					<Icon icon={Plus} />
					<Text class="text-sm text-foreground">{tr("Mount", "挂载")}</Text>
				</Button>
			</View>
		);
	}
	function cards() {
		const columns = windowSize().width >= 1024 ? 2 : 1;
		const groups = [];
		for (let i = 0; i < rows().length; i += columns) {
			const pair = rows().slice(i, i + columns);
			groups.push(
				<View class="flex-row gap-4">
					{pair.map(card)}
					{pair.length < columns && <View class="flex-1" />}
				</View>,
			);
		}
		return groups;
	}
	return (
		<View class="flex-1">
			<Header title="Benchmarks" />
			<Scroll class="flex-1">
				<View class="px-10 py-[30px] gap-6">
					<View class="flex-row flex-wrap items-center justify-between gap-4">
						<View class="gap-1.5">
							<View class="h-[41px] justify-center">
								<Heading title="Benchmarks" />
							</View>
							<Text class="text-[15px] leading-[22px] text-secondary-foreground">
								{tr(
									"Choose a benchmark. Mount it to a Workspace. Compare your Agents.",
									"选择一套评测题，挂载到工作区，对比你的 Agent。",
								)}
							</Text>
						</View>
						<Menu
							align="end"
							popupClass="w-[220px] p-2 rounded-xl border border-border bg-background shadow-lg"
							offset={6}
							trigger={
								<Button class="h-9 w-[107px] flex-row items-center justify-center gap-2 rounded-lg bg-foreground hover:opacity-90">
									<Icon icon={Plus} class="text-background" />
									<Text class="text-sm font-medium text-background">
										{tr("Add new", "新建")}
									</Text>
								</Button>
							}
						>
							{(["editor", "import", "public", "drafts"] as const).map(
								(name, i) => (
									<MenuItem
										class="h-9 justify-center px-3 rounded-md hover:bg-muted"
										onSelect={() => props.navigate({ name })}
									>
										<Text class="text-sm text-foreground">
											{
												[
													tr("New benchmark", "新建 Benchmark"),
													tr("Import folder", "导入文件夹"),
													tr("Add public benchmark", "添加公开评测"),
													tr("Drafts", "草稿"),
												][i]
											}
										</Text>
									</MenuItem>
								),
							)}
						</Menu>
					</View>
					<View class="max-w-[640px] flex-row items-center gap-2 h-10 px-3 rounded-lg border border-border">
						<Icon icon={Search} class="text-muted-foreground" />
						<Input
							class="flex-1 text-sm text-foreground"
							value={search()}
							onChange={(e) => search.set(e.value)}
							placeholder={tr("Search benchmarks", "搜索 Benchmark")}
							maxLength={1000}
						/>
					</View>
					<View class="flex-row flex-wrap items-center gap-2">
						<Button
							class={
								all()
									? "min-w-[126px] h-8 items-center justify-center rounded-full bg-foreground"
									: "min-w-[126px] h-8 items-center justify-center rounded-full border border-border"
							}
							onPress={clear}
						>
							<Text
								class={
									all()
										? "text-sm font-medium text-background"
										: "text-sm font-medium text-foreground"
								}
							>
								{tr("All benchmarks", "全部 Benchmark")}
							</Text>
						</Button>
						<Popover
							align="start"
							offset={6}
							trigger={
								<Button class="min-w-[100px] h-8 px-2.5 flex-row gap-1.5 items-center justify-center rounded-full border border-border hover:bg-muted">
									<Icon icon={TagIcon} />
									<Text class="text-sm font-medium text-foreground">
										{tr("Tags", "标签") +
											(selected().length ? " (" + selected().length + ")" : "")}
									</Text>
								</Button>
							}
						>
							<View class="w-[250px] p-2 gap-2 rounded-xl border border-border bg-background shadow-lg">
								<Field
									value={tagQuery()}
									onChange={(q) => tagQuery.set(q)}
									placeholder={tr("Search tags…", "搜索标签…")}
								/>
								<Scroll class="max-h-[260px]">
									{(tags() ?? [])
										.filter((tag) =>
											tag.name.toLowerCase().includes(tagQuery().toLowerCase()),
										)
										.map((tag) => (
											<Button
												class="flex-row items-center gap-2 h-9 px-2 rounded-md hover:bg-muted"
												onPress={() =>
													selected.update((ids) =>
														ids.includes(tag.id)
															? ids.filter((id) => id !== tag.id)
															: ids.concat(tag.id),
													)
												}
											>
												<Icon icon={tagIcon(tag.icon)} />
												<Text class="flex-1 text-sm text-foreground">
													{tag.name}
												</Text>
												{selected().includes(tag.id) && <Icon icon={Check} />}
											</Button>
										))}
								</Scroll>
								<Action
									label={tr("Clear tags", "清空标签")}
									onPress={() => selected.set([])}
								/>
							</View>
						</Popover>
						<Filter
							label={sortNames()[order()]}
							title={tr("Sort by", "排序方式")}
							icon={ArrowDownUp}
							options={sortNames()}
							active={order()}
							choose={(i) => order.set(i)}
						/>
						<Filter
							label={author() ? authorNames()[author()] : tr("Author", "作者")}
							title={tr("Filter by author", "按作者筛选")}
							icon={UserSearch}
							options={authorNames()}
							active={author()}
							choose={(i) => author.set(i)}
						/>
					</View>
					<View class="gap-4">
						{cards()}
						{result.error() ? (
							<Action
								label={tr("Retry", "重试")}
								onPress={() => result.refetch()}
							/>
						) : !rows().length ? (
							<View class="p-6 items-center">
								<Caption
									text={
										result.loading()
											? tr("Loading…", "加载中…")
											: tr(
													"No benchmarks found. Create one or clear the filters.",
													"没有匹配的 Benchmark。可以新建或清除筛选条件。",
												)
									}
								/>
							</View>
						) : (
							result()?.more && (
								<Action
									label={tr("Load more", "加载更多")}
									disabled={result.loading()}
									onPress={next}
								/>
							)
						)}
					</View>
				</View>
			</Scroll>
		</View>
	);
};

export { Catalog };
