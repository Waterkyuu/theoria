import { signal, Text, View } from "nsh";
import { FileDialog } from "nsh/desktop";
import { Benchmarks } from "theoria-native";
import { Action, Caption, Heading } from "../../../components/ui/controls";
import { notify, refresh } from "../../../stores/desktop";
import { tr } from "../../../utils/i18n";
import { emptyCase } from "../../../utils/benchmark";
import {
	useTagSelection,
	useOperation,
	useQuery,
} from "../../../hooks/use-benchmark";
import {
	type PageProps,
	type Detail,
	type Document,
	type Draft,
} from "../../../types/benchmark";
import { Labeled, Tags, CreateTag } from "./fields";

type DraftSummary = Pick<Draft, "id" | "revision"> &
	Pick<Document, "name"> & {
		/**
		 * Editable case count.
		 */
		caseCount: number;
	};
type ImportPreview = Pick<Document, "name" | "description"> &
	Pick<DraftSummary, "caseCount"> &
	Pick<Draft, "issues"> & {
		/**
		 * Files copied on confirmation.
		 */
		fileCount: number;
	};

/**
 * Fetch the selected document only when it is opened for editing.
 */
const Drafts = (props: PageProps) => {
	const page = signal(0);
	const drafts = useQuery<DraftSummary[]>(() => Benchmarks.drafts(page()));
	const opening = useOperation();
	return (
		<View class="gap-4">
			<Heading title={tr("Drafts", "草稿")} />
			{drafts()?.map((row) => (
				<View class="gap-2 p-4 rounded-xl border border-border">
					<Text class="text-base font-semibold text-foreground">
						{row.name || tr("Untitled draft", "未命名草稿")}
					</Text>
					<Caption
						text={
							row.caseCount +
							tr(" cases · Revision ", " 个用例 · 修订版 ") +
							row.revision
						}
					/>
					<View class="self-start">
						<Action
							label={tr("Edit", "编辑")}
							onPress={() =>
								opening.run(
									() => Benchmarks.draft(row.id),
									(value) =>
										props.navigate({ name: "editor", draft: value as Draft }),
								)
							}
						/>
					</View>
				</View>
			))}
			{!drafts()?.length && (
				<Caption
					text={
						drafts()
							? tr("No drafts.", "暂无草稿。")
							: tr("Loading…", "加载中…")
					}
				/>
			)}
			<View class="flex-row gap-2">
				{page() > 0 && (
					<Action
						label={tr("Previous", "上一页")}
						onPress={() => page.update((n) => n - 1)}
					/>
				)}
				{drafts()?.length === 30 && (
					<Action
						label={tr("Next", "下一页")}
						onPress={() => page.update((n) => n + 1)}
					/>
				)}
			</View>
		</View>
	);
};

/**
 * Preview the selected folder and require confirmation before copying files.
 */
const ImportFolder = (props: PageProps) => {
	const path = signal("");
	const tag = useTagSelection();
	const preview = signal<ImportPreview>();
	const action = useOperation();
	return (
		<View class="gap-4">
			<Heading
				title={tr("Import a benchmark folder", "导入 Benchmark 文件夹")}
			/>
			<View class="flex-row gap-2">
				<Action
					label={tr("Choose folder", "选择文件夹")}
					disabled={action.busy()}
					onPress={() =>
						action.run(
							() => FileDialog.openFolder(),
							(folder) => {
								if (folder) {
									path.set(folder);
									preview.set(undefined);
								}
							},
						)
					}
				/>
				<CreateTag created={tag.created} />
			</View>
			<Caption
				text={
					path() ||
					tr(
						"Review files before copying them to local storage.",
						"复制到本地存储前请检查文件。",
					)
				}
			/>
			<Tags tags={tag.tags() ?? []} selected={tag.selected} />
			<Action
				label={tr("Review folder", "预览文件夹")}
				disabled={action.busy() || !path()}
				onPress={() =>
					action.run(
						() => Benchmarks.previewImport(path()),
						(value) => preview.set(value as ImportPreview),
					)
				}
			/>
			<If when={preview()}>
				{(data) => (
					<View class="gap-2">
						<Heading title={data().name} />
						<Caption text={data().description} />
						<Caption
							text={
								data().caseCount +
								tr(" cases · ", " 个用例 · ") +
								data().fileCount +
								tr(" files", " 个文件")
							}
						/>
						{data().issues.map((issue) => (
							<Caption text={issue.field + " · " + issue.code} />
						))}
						<Action
							primary
							label={tr("Import folder", "导入文件夹")}
							disabled={
								action.busy() || !tag.selected() || !!data().issues.length
							}
							onPress={() =>
								action.run(
									() => Benchmarks.importFolder(path(), tag.selected()!),
									(value) =>
										props.navigate({ name: "editor", draft: value as Draft }),
								)
							}
						/>
					</View>
				)}
			</If>
		</View>
	);
};

/**
 * Publish a fixed subset of upstream tasks with their original verifier.
 */
const PublicSuite = (props: PageProps) => {
	const tag = useTagSelection(),
		terminal = signal(true),
		names = signal("");
	const adding = useOperation();
	const publish = () =>
		adding.run(
			async () => {
				const dataset = terminal() ? "terminal-bench" : "swebench-verified";
				const version = terminal() ? "2.0" : "1.0";
				const document: Document = {
					schemaVersion: 1,
					runner: { kind: "harbor", dataset, version },
					name: dataset + "@" + version,
					description:
						"Pinned upstream tasks evaluated with their original environment and verifier.",
					source: "Harbor 0.26.0",
					tagId: tag.selected(),
					cases: names()
						.split(/[\s,]+/)
						.filter(Boolean)
						.map((name) => ({
							...emptyCase(true),
							name,
							prompt: name,
							timeoutMinutes: 30,
						})),
				};
				const draft = (await Benchmarks.saveDraft({ document })) as Draft;
				if (draft.issues.length) return draft;
				return (await Benchmarks.publish(draft.id, draft.revision)) as Detail;
			},
			(result) => {
				if ("issues" in result) {
					notify(result.issues[0].field + " · " + result.issues[0].code);
					props.navigate({ name: "editor", draft: result });
				} else {
					refresh();
					props.navigate({ name: "overview", detail: result });
				}
			},
		);
	return (
		<View class="gap-4">
			<Heading title={tr("Add public benchmark", "添加公开评测")} />
			<Caption
				text={tr(
					"Requires Harbor 0.26.0, Docker, and credentials available to the container agent. Setup and results stay local.",
					"需要 Harbor 0.26.0、Docker，以及容器内 Agent 可用的凭证。运行配置和结果保存在本地。",
				)}
			/>
			<View class="flex-row gap-2">
				<Action
					label={tr("Set up evaluation environment", "准备评测环境")}
					onPress={() => props.navigate({ name: "environment" })}
				/>
				<CreateTag created={tag.created} />
			</View>
			<Caption text={tr("Dataset release", "评测集版本")} />
			<View class="flex-row gap-2">
				<Action
					label="Terminal-Bench 2.0"
					primary={terminal()}
					onPress={() => terminal.set(true)}
				/>
				<Action
					label="SWE-bench Verified 1.0"
					primary={!terminal()}
					onPress={() => terminal.set(false)}
				/>
			</View>
			<Tags tags={tag.tags() ?? []} selected={tag.selected} />
			<Labeled
				label={tr("Upstream task names", "上游题目名称")}
				testID="task-names"
				value={names()}
				lines={4}
				limit={13000}
				change={(v) => names.set(v)}
			/>
			<Caption
				text={tr(
					"Enter exact task names, separated by commas or newlines.",
					"填写准确的上游题目名称，用逗号或换行分隔。",
				)}
			/>
			<Action
				primary
				disabled={adding.busy() || !tag.selected() || !names().trim()}
				label={tr("Add public benchmark", "添加公开评测")}
				onPress={publish}
			/>
		</View>
	);
};

export { Drafts, ImportFolder, PublicSuite };
