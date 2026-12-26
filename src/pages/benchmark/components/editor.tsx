import { signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import { FileDialog } from "nsh/desktop";
import { Benchmarks } from "theoria-native";
import { Action, Caption, Field } from "../../../components/ui/controls";
import { notify, refresh } from "../../../stores/desktop";
import { tr } from "../../../utils/i18n";
import { emptyCase } from "../../../utils/benchmark";
import { useTagSelection, useOperation } from "../../../hooks/use-benchmark";
import {
	type Asset,
	type Case,
	type Check,
	type PageProps,
	type Detail,
	type Document,
	type Draft,
	type Issue,
} from "../../../types/benchmark";
import { Labeled, Tags, CreateTag, AssetPreview } from "./fields";

type RowProps<T> = {
	/**
	 * Editable row.
	 */
	item: T;
	/**
	 * Replace the row without moving focus.
	 */
	change: (item: T) => void;
	/**
	 * Remove the current row.
	 */
	remove: () => void;
};
type CaseProps = RowProps<Case> & {
	/**
	 * Current zero-based case position.
	 */
	index: number;
	/**
	 * Upstream suites provide their own checks.
	 */
	external: boolean;
};

/**
 * Update the selected rule while preserving its type-specific fields.
 */
const CheckEditor = (props: RowProps<Check>) => {
	const patch = (
		change: Partial<
			Pick<Asset, "path"> & {
				/**
				 * Replacement text or JSON.
				 */
				expected: string;
			}
		>,
	) => props.change({ ...props.item, ...change });
	const titles = () => ({
		answer: tr("Final answer", "最终答案"),
		file_exists: tr("File exists", "文件存在"),
		file_text: tr("File text", "文件文本"),
		file_json: tr("File JSON", "文件 JSON"),
		python: tr("Python script", "Python 脚本"),
	});
	return (
		<View class="gap-2 p-3 border border-border rounded-lg">
			<View class="flex-row items-center justify-between">
				<Caption text={titles()[props.item.kind]} />
				<Action label={tr("Remove check", "移除校验")} onPress={props.remove} />
			</View>
			{"path" in props.item && (
				<Field
					value={props.item.path}
					onChange={(path) => patch({ path })}
					placeholder={tr("Relative path", "相对路径")}
				/>
			)}
			{"expected" in props.item && (
				<Labeled
					lines={2}
					limit={65536}
					testID="expected-answer"
					label={
						props.item.kind === "answer"
							? tr("Expected answer", "预期答案")
							: props.item.kind === "file_json"
								? tr("Expected JSON", "预期 JSON")
								: tr("Expected text", "预期文本")
					}
					value={props.item.expected}
					change={(expected) => patch({ expected })}
				/>
			)}
			{props.item.kind === "python" && (
				<AssetPreview file={props.item.script} />
			)}
		</View>
	);
};

/**
 * Manage starting files and checks independently for each case.
 */
const CaseEditor = (props: CaseProps) => {
	const path = signal(""),
		text = signal(""),
		writing = signal(false);
	const fileAction = useOperation();
	const patch = (data: Partial<Case>) =>
		props.change({ ...props.item, ...data });
	const attach = (file: Asset) => {
		const files = props.item.inputFiles;
		if (
			files.some((old) => old.path.toLowerCase() === file.path.toLowerCase())
		) {
			notify(
				tr(
					"A file with this path is already attached.",
					"已添加相同路径的文件。",
				),
			);
			return;
		}
		patch({ inputFiles: files.concat(file) });
		writing.set(false);
		path.set("");
		text.set("");
	};
	const add = (check: Check) =>
		patch({ checks: props.item.checks.concat(check) });
	const pick = (python: boolean) =>
		fileAction.run(
			async () => {
				const source = await FileDialog.openFile();
				if (!source) return null;
				const filename = source.split(/[\\/]/).pop()!;
				return (await Benchmarks.importAsset(source, filename)) as Asset;
			},
			(file) => {
				if (!file) return;
				if (python) add({ kind: "python", script: file });
				else attach(file);
			},
		);
	return (
		<View class="gap-6 p-4 border border-border rounded-xl">
			<View class="flex-row items-center justify-between">
				<Text class="text-sm font-semibold text-foreground">
					{tr("Cases ", "用例 ") + (props.index + 1)}
				</Text>
				<Button
					class="h-8 px-3 rounded-full justify-center bg-destructive hover:opacity-90 active:opacity-70"
					onPress={props.remove}
				>
					<Text class="text-sm font-medium text-primary-foreground">
						{tr("Remove case", "删除用例")}
					</Text>
				</Button>
			</View>
			<Labeled
				label={tr("Case name", "用例名称")}
				testID="case-name"
				value={props.item.name}
				change={(name) => patch({ name })}
				limit={120}
			/>
			<Labeled
				label={tr("Task requirements", "任务要求")}
				testID="case-prompt"
				value={props.item.prompt}
				change={(prompt) => patch({ prompt })}
				lines={4}
				limit={16000}
			/>
			<View class="max-w-[240px]">
				<Labeled
					label={tr("Time limit (minutes)", "限时（分钟）")}
					testID="case-timeout"
					limit={2}
					value={String(props.item.timeoutMinutes || "")}
					change={(v) => {
						if (/^\d*$/.test(v)) patch({ timeoutMinutes: Number(v) });
					}}
				/>
			</View>
			<If when={!props.external}>
				<View class="gap-2">
					<View class="flex-row flex-wrap items-center gap-2">
						<Text class="flex-1 text-sm font-semibold text-foreground">
							{tr("Starting files", "起始文件")}
						</Text>
						<Action
							label={tr("Create text file", "新建文本文件")}
							onPress={() => writing.set(!writing())}
						/>
						<Action
							label={tr("Add input file", "添加输入文件")}
							onPress={() => pick(false)}
							disabled={fileAction.busy()}
						/>
					</View>
					<If when={writing()}>
						<Field
							placeholder={tr("Relative file path", "相对文件路径")}
							value={path()}
							onChange={(v) => path.set(v)}
						/>
						<Labeled
							label={tr("File content", "文件内容")}
							value={text()}
							change={(v) => text.set(v)}
							lines={4}
						/>
						<Action
							primary
							label={tr("Save input file", "保存输入文件")}
							disabled={fileAction.busy() || !path().trim()}
							onPress={() =>
								fileAction.run(
									() => Benchmarks.saveTextAsset(path().trim(), text()),
									(data) => attach(data as Asset),
								)
							}
						/>
					</If>
					<Each of={props.item.inputFiles}>
						{(file, i) => (
							<View class="flex-row items-start gap-2">
								<View class="flex-1">
									<AssetPreview file={file()} />
								</View>
								<Action
									label={tr("Remove", "移除")}
									onPress={() =>
										patch({
											inputFiles: props.item.inputFiles.filter(
												(_, index) => index !== i(),
											),
										})
									}
								/>
							</View>
						)}
					</Each>
				</View>
				<View class="gap-3">
					<Text class="text-sm font-semibold text-foreground">
						{tr("Checks", "校验")}
					</Text>
					<View class="flex-row flex-wrap gap-2">
						<Action
							label={tr("Answer", "答案")}
							onPress={() => add({ kind: "answer", expected: "" })}
						/>
						<Action
							label={tr("File exists", "文件存在")}
							onPress={() => add({ kind: "file_exists", path: "" })}
						/>
						<Action
							label={tr("File text", "文件文本")}
							onPress={() => add({ kind: "file_text", path: "", expected: "" })}
						/>
						<Action
							label={tr("File JSON", "文件 JSON")}
							onPress={() => add({ kind: "file_json", path: "", expected: "" })}
						/>
						<Action
							label={tr("Python script", "Python 脚本")}
							onPress={() => pick(true)}
							disabled={fileAction.busy()}
						/>
					</View>
					<Each of={props.item.checks} key="index">
						{(check, i) => (
							<CheckEditor
								item={check()}
								change={(value) =>
									patch({
										checks: props.item.checks.map((check, index) =>
											index === i() ? value : check,
										),
									})
								}
								remove={() =>
									patch({
										checks: props.item.checks.filter(
											(_, index) => index !== i(),
										),
									})
								}
							/>
						)}
					</Each>
				</View>
			</If>
		</View>
	);
};

/**
 * Save the draft revision before publishing and retain it if publishing fails.
 */
const Editor = (
	props: PageProps & {
		/**
		 * Saved content when resuming an edit.
		 */
		draft?: Draft;
	},
) => {
	const draft = signal(props.draft);
	const doc = props.draft?.document;
	const name = signal(doc?.name ?? ""),
		description = signal(doc?.description ?? "");
	const tag = useTagSelection(doc?.tagId);
	const external = doc?.runner.kind === "harbor";
	const cases = signal(doc?.cases ?? [emptyCase(false)]);
	const saving = useOperation();
	const issues = signal<Issue[]>([]);
	const save = (publish: boolean) =>
		saving.run(
			async () => {
				const document: Document = {
					schemaVersion: 1,
					runner: doc?.runner ?? { kind: "native" },
					name: name(),
					description: description(),
					tagId: tag.selected(),
					source: doc?.source ?? null,
					cases: cases(),
				};
				const previous = draft();
				const saved = (await Benchmarks.saveDraft({
					id: previous?.id ?? null,
					revision: previous?.revision ?? null,
					benchmarkId: previous?.benchmarkId ?? null,
					document,
				})) as Draft;
				draft.set(saved);
				issues.set(publish ? saved.issues : []);
				if (!publish || saved.issues.length) return null;
				return (await Benchmarks.publish(saved.id, saved.revision)) as Detail;
			},
			(result) => {
				if (result) {
					refresh();
					props.navigate({ name: "overview", detail: result });
				} else if (!publish) notify(tr("Draft saved.", "草稿已保存。"));
				else notify(issues()[0].field + " · " + issues()[0].code);
			},
		);
	return (
		<View class="gap-6">
			<View class="flex-row items-center justify-between">
				<Text class="text-2xl font-semibold text-foreground">
					{doc
						? doc.name || tr("Untitled draft", "未命名草稿")
						: tr("New benchmark", "新建 Benchmark")}
				</Text>
				<CreateTag created={tag.created} />
			</View>
			<Labeled
				label={tr("Name", "名称")}
				testID="benchmark-name"
				limit={80}
				value={name()}
				change={(v) => name.set(v)}
			/>
			<Labeled
				label={tr("Description", "描述")}
				testID="benchmark-description"
				limit={1000}
				lines={3}
				value={description()}
				change={(v) => description.set(v)}
			/>
			<Tags tags={tag.tags() ?? []} selected={tag.selected} />
			<View class="gap-2">
				<Text class="text-lg font-semibold text-foreground">
					{tr("Cases", "用例")}
				</Text>
				{!external && (
					<Caption
						text={tr(
							"Add public starting files and one or more automatic checks. All checks must pass.",
							"添加公开的起始文件及至少一项自动校验。所有校验均须通过。",
						)}
					/>
				)}
			</View>
			<Each of={cases()} key="index">
				{(item, i) => (
					<CaseEditor
						item={item()}
						index={i()}
						external={external}
						change={(updated) =>
							cases.update((items) =>
								items.map((value, index) => (index === i() ? updated : value)),
							)
						}
						remove={() =>
							cases.update((items) => items.filter((_, index) => index !== i()))
						}
					/>
				)}
			</Each>
			<View class="self-start">
				<Action
					label={tr("Add case", "添加用例")}
					disabled={cases().length >= 100}
					onPress={() =>
						cases.update((items) => items.concat(emptyCase(external)))
					}
				/>
			</View>
			{issues().map((issue) => (
				<Text class="text-sm text-destructive">
					{issue.field + " · " + issue.code}
				</Text>
			))}
			<View class="flex-row justify-end gap-2 border-t border-border py-4">
				<Action
					disabled={saving.busy()}
					label={tr("Save draft", "保存草稿")}
					onPress={() => save(false)}
				/>
				<Action
					disabled={saving.busy() || !tag.selected() || !cases().length}
					primary
					label={tr("Publish", "发布")}
					onPress={() => save(true)}
				/>
			</View>
		</View>
	);
};

export { Editor };
