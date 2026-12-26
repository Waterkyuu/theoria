import { signal, Text, View } from "nsh";
import { Button, Editor as FileEditor } from "nsh/base";
import { FileDialog } from "nsh/desktop";
import { Benchmarks } from "theoria-native";
import { Action, Caption, Field } from "~/components/ui/controls";
import { notify, refresh } from "~/stores/desktop";
import { t } from "nsh/i18n";
import { emptyCase } from "~/utils/benchmark";
import { useTagSelection, useOperation } from "~/hooks/use-benchmark";
import {
	type Asset,
	type Case,
	type Check,
	type PageProps,
	type Detail,
	type Document,
	type Draft,
	type Issue,
} from "~/types/benchmark";
import { Labeled, Tags, CreateTag, AssetPreview } from "./fields";

type RowProps<T> = {
	/** Editable row. */
	item: T;
	/** Replace the row without moving focus. */
	change: (item: T) => void;
	/** Remove the current row. */
	remove: () => void;
};
type CaseProps = RowProps<Case> & {
	/** Current zero-based case position. */
	index: number;
	/** Upstream suites provide their own checks. */
	external: boolean;
};

/**
 * Update the selected rule while preserving its type-specific fields.
 */
const CheckEditor = (props: RowProps<Check>) => {
	const patch = (
		change: Partial<
			Pick<Asset, "path"> & {
				/** Replacement text or JSON. */
				expected: string;
			}
		>,
	) => props.change({ ...props.item, ...change });
	const titles = () => ({
		answer: t("benchmark.finalAnswer"),
		file_exists: t("benchmark.fileExists"),
		file_text: t("benchmark.fileText"),
		file_json: t("benchmark.fileJson"),
		python: t("benchmark.python"),
	});
	return (
		<View class="gap-2 p-3 border border-border rounded-lg">
			<View class="flex-row items-center justify-between">
				<Caption text={titles()[props.item.kind]} />
				<Action label={t("benchmark.removeCheck")} onPress={props.remove} />
			</View>
			{"path" in props.item && (
				<Field
					value={props.item.path}
					onChange={(path) => patch({ path })}
					placeholder={t("benchmark.relativePath")}
				/>
			)}
			{"expected" in props.item && (
				<Labeled
					lines={2}
					limit={65536}
					testID="expected-answer"
					label={
						props.item.kind === "answer"
							? t("benchmark.expectedAnswer")
							: props.item.kind === "file_json"
								? t("benchmark.expectedJson")
								: t("benchmark.expectedText")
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
			notify(t("benchmark.duplicatePath"));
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
					{t("benchmark.caseNumber", { count: props.index + 1 })}
				</Text>
				<Button
					class="h-8 px-3 rounded-full justify-center bg-destructive hover:opacity-90 active:opacity-70"
					onPress={props.remove}
				>
					<Text class="text-sm font-medium text-primary-foreground">
						{t("benchmark.removeCase")}
					</Text>
				</Button>
			</View>
			<Labeled
				label={t("benchmark.caseName")}
				testID="case-name"
				value={props.item.name}
				change={(name) => patch({ name })}
				limit={120}
			/>
			<Labeled
				label={t("benchmark.requirements")}
				testID="case-prompt"
				value={props.item.prompt}
				change={(prompt) => patch({ prompt })}
				lines={4}
				limit={16000}
			/>
			<View class="max-w-[240px]">
				<Labeled
					label={t("benchmark.timeLimit")}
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
							{t("benchmark.startingFiles")}
						</Text>
						<Action
							label={t("benchmark.createFile")}
							onPress={() => writing.set(!writing())}
						/>
						<Action
							label={t("benchmark.addFile")}
							onPress={() => pick(false)}
							disabled={fileAction.busy()}
						/>
					</View>
					<If when={writing()}>
						<Field
							placeholder={t("benchmark.relativeFilePath")}
							value={path()}
							onChange={(v) => path.set(v)}
						/>
						<Caption text={t("benchmark.fileContent")} />
						<FileEditor
							testID="benchmark-file-content"
							accessibilityLabel={t("benchmark.fileContent")}
							language={path().trim()}
							value={text()}
							onChange={({ value }) => text.set(value)}
							softWrap
							class="h-[102px] rounded-lg border border-border text-foreground focus:border-primary"
						/>
						<Action
							primary
							label={t("benchmark.saveFile")}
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
									label={t("common.remove")}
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
						{t("benchmark.checks")}
					</Text>
					<View class="flex-row flex-wrap gap-2">
						<Action
							label={t("benchmark.answer")}
							onPress={() => add({ kind: "answer", expected: "" })}
						/>
						<Action
							label={t("benchmark.fileExists")}
							onPress={() => add({ kind: "file_exists", path: "" })}
						/>
						<Action
							label={t("benchmark.fileText")}
							onPress={() => add({ kind: "file_text", path: "", expected: "" })}
						/>
						<Action
							label={t("benchmark.fileJson")}
							onPress={() => add({ kind: "file_json", path: "", expected: "" })}
						/>
						<Action
							label={t("benchmark.python")}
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
		/** Saved content when resuming an edit. */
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
				} else if (!publish) notify(t("drafts.saved"));
				else notify(issues()[0].field + " · " + issues()[0].code);
			},
		);
	return (
		<View class="gap-6">
			<View class="flex-row items-center justify-between">
				<Text class="text-2xl font-semibold text-foreground">
					{doc ? doc.name || t("drafts.untitled") : t("catalog.newBenchmark")}
				</Text>
				<CreateTag created={tag.created} />
			</View>
			<Labeled
				label={t("common.name")}
				testID="benchmark-name"
				limit={80}
				value={name()}
				change={(v) => name.set(v)}
			/>
			<Labeled
				label={t("common.description")}
				testID="benchmark-description"
				limit={1000}
				lines={3}
				value={description()}
				change={(v) => description.set(v)}
			/>
			<Tags tags={tag.tags() ?? []} selected={tag.selected} />
			<View class="gap-2">
				<Text class="text-lg font-semibold text-foreground">
					{t("benchmark.cases")}
				</Text>
				{!external && <Caption text={t("benchmark.casesHelp")} />}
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
					label={t("benchmark.addCase")}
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
					label={t("benchmark.saveDraft")}
					onPress={() => save(false)}
				/>
				<Action
					disabled={saving.busy() || !tag.selected() || !cases().length}
					primary
					label={t("benchmark.publish")}
					onPress={() => save(true)}
				/>
			</View>
		</View>
	);
};

export { Editor };
