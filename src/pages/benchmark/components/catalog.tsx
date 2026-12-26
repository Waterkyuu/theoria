import { batch, computed, Scroll, signal, Text, View, windowSize } from "nsh";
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
import {
	benchmarkDetail,
	benchmarkTags,
	useCatalog,
} from "~/queries/benchmark";
import { queryClient } from "~/queries/client";
import { useQuery } from "~/hooks/use-query";
import {
	Action,
	Caption,
	Field,
	Header,
	Heading,
} from "~/components/ui/controls";
import { t } from "nsh/i18n";
import { useOperation } from "~/hooks/use-benchmark";
import { type PageProps, type Summary } from "~/types/benchmark";
import { tagIcon } from "./fields";

type FilterProps = {
	/** Lucide glyph for this filter. */
	icon: string;
	/** Current selection on the trigger. */
	label: string;
	/** Accessible name of the filter. */
	title: string;
	/** Choices in service sort order. */
	options: string[];
	/** Active choice index. */
	active: number;
	/** Apply a new filter. */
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
	const tags = useQuery(benchmarkTags);
	const selected = signal<string[]>([]);
	const tagQuery = signal("");
	const search = signal("");
	const order = signal(0);
	const author = signal(0);
	const sorts = ["newest", "updated", "oldest", "alphabetical"];
	const sortNames = () => [
		t("catalog.newest"),
		t("catalog.updated"),
		t("catalog.oldest"),
		t("catalog.alphabetical"),
	];
	const authors = [null, "platform", "myself"];
	const authorNames = () => [
		t("catalog.allAuthors"),
		t("catalog.platform"),
		t("catalog.myself"),
	];
	const clear = () =>
		batch(() => {
			search.set("");
			selected.set([]);
			author.set(0);
		});
	const all = () => !selected().length && !author() && !search();
	const result = useCatalog(() => ({
		query: search(),
		ids: selected(),
		by: authors[author()],
		sort: sorts[order()],
	}));
	const rows = computed(() => result().data?.pages.flat() ?? []);
	const opening = useOperation();
	function card(row: Summary) {
		const tag = tags().data?.find((item) => item.id === row.tagId);
		return (
			<View class="flex-1 gap-4 rounded-xl border border-border bg-background p-6">
				<Button
					class="gap-4"
					onPress={() =>
						opening.run(
							() => queryClient.fetchQuery(benchmarkDetail(row.id, null)),
							(data) => props.navigate({ name: "overview", detail: data }),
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
						text={t("catalog.automaticChecks", { count: row.caseCount })}
					/>
				</Button>
				<Button
					class="self-start flex-row items-center justify-center gap-2 h-9 min-w-28 rounded-lg border border-border hover:bg-muted"
					onPress={() => props.navigate({ name: "mount", summary: row })}
				>
					<Icon icon={Plus} />
					<Text class="text-sm text-foreground">{t("catalog.mount")}</Text>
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
			<Header title={t("sidebar.benchmarks")} />
			<Scroll class="flex-1">
				<View class="px-10 py-[30px] gap-6">
					<View class="flex-row flex-wrap items-center justify-between gap-4">
						<View class="gap-1.5">
							<View class="h-[41px] justify-center">
								<Heading title={t("sidebar.benchmarks")} />
							</View>
							<Text class="text-[15px] leading-[22px] text-secondary-foreground">
								{t("catalog.description")}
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
										{t("catalog.add")}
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
													t("catalog.newBenchmark"),
													t("catalog.importFolder"),
													t("catalog.addPublic"),
													t("catalog.drafts"),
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
							placeholder={t("catalog.search")}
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
								{t("catalog.all")}
							</Text>
						</Button>
						<Popover
							align="start"
							offset={6}
							trigger={
								<Button class="min-w-[100px] h-8 px-2.5 flex-row gap-1.5 items-center justify-center rounded-full border border-border hover:bg-muted">
									<Icon icon={TagIcon} />
									<Text class="text-sm font-medium text-foreground">
										{t("catalog.tags") +
											(selected().length ? " (" + selected().length + ")" : "")}
									</Text>
								</Button>
							}
						>
							<View class="w-[250px] p-2 gap-2 rounded-xl border border-border bg-background shadow-lg">
								<Field
									value={tagQuery()}
									onChange={(q) => tagQuery.set(q)}
									placeholder={t("catalog.searchTags")}
								/>
								<Scroll class="max-h-[260px]">
									{(tags().data ?? [])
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
									label={t("catalog.clearTags")}
									onPress={() => selected.set([])}
								/>
							</View>
						</Popover>
						<Filter
							label={sortNames()[order()]}
							title={t("catalog.sortBy")}
							icon={ArrowDownUp}
							options={sortNames()}
							active={order()}
							choose={(i) => order.set(i)}
						/>
						<Filter
							label={author() ? authorNames()[author()] : t("catalog.author")}
							title={t("catalog.filterAuthor")}
							icon={UserSearch}
							options={authorNames()}
							active={author()}
							choose={(i) => author.set(i)}
						/>
					</View>
					<View class="gap-4">
						{cards()}
						{result().isError ? (
							<Action
								label={t("app.retry")}
								onPress={() => result().refetch()}
							/>
						) : !rows().length ? (
							<View class="p-6 items-center">
								<Caption
									text={
										result().isFetching
											? t("common.loading")
											: t("catalog.empty")
									}
								/>
							</View>
						) : (
							result().hasNextPage && (
								<Action
									label={t("catalog.more")}
									disabled={result().isFetching}
									onPress={() => result().fetchNextPage()}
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
