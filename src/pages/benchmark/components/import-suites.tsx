import { useQuery } from "~/hooks/use-query";
import { benchmarkDrafts } from "~/queries/benchmark";
import { signal, Text, View } from "nsh";
import { FileDialog } from "nsh/desktop";
import { Benchmarks } from "theoria-native";
import { Action, Caption, Heading } from "~/components/ui/controls";
import { notify, refresh } from "~/stores/desktop";
import { t } from "nsh/i18n";
import { emptyCase } from "~/utils/benchmark";
import { useTagSelection, useOperation } from "~/hooks/use-benchmark";
import {
	type PageProps,
	type Detail,
	type Document,
	type Draft,
	type DraftSummary,
} from "~/types/benchmark";
import { Labeled, Tags, CreateTag } from "./fields";

type ImportPreview = Pick<Document, "name" | "description"> &
	Pick<DraftSummary, "caseCount"> &
	Pick<Draft, "issues"> & {
		/** Files copied on confirmation. */
		fileCount: number;
	};

/**
 * Fetch the selected document only when it is opened for editing.
 */
const Drafts = (props: PageProps) => {
	const page = signal(0);
	const drafts = useQuery(() => benchmarkDrafts(page()));
	const opening = useOperation();
	return (
		<View class="gap-4">
			<Heading title={t("catalog.drafts")} />
			{drafts().data?.map((row) => (
				<View class="gap-2 p-4 rounded-xl border border-border">
					<Text class="text-base font-semibold text-foreground">
						{row.name || t("drafts.untitled")}
					</Text>
					<Caption
						text={t("drafts.revision", {
							count: row.caseCount,
							revision: row.revision,
						})}
					/>
					<View class="self-start">
						<Action
							label={t("common.edit")}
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
			{!drafts().data?.length && (
				<Caption
					text={drafts().data ? t("drafts.empty") : t("common.loading")}
				/>
			)}
			<View class="flex-row gap-2">
				{page() > 0 && (
					<Action
						label={t("common.previous")}
						onPress={() => page.update((n) => n - 1)}
					/>
				)}
				{drafts().data?.length === 30 && (
					<Action
						label={t("common.next")}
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
			<Heading title={t("import.folderTitle")} />
			<View class="flex-row gap-2">
				<Action
					label={t("import.choose")}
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
			<Caption text={path() || t("import.reviewHelp")} />
			<Tags tags={tag.tags() ?? []} selected={tag.selected} />
			<Action
				label={t("import.review")}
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
							text={t("import.summary", {
								cases: data().caseCount,
								files: data().fileCount,
							})}
						/>
						{data().issues.map((issue) => (
							<Caption text={issue.field + " · " + issue.code} />
						))}
						<Action
							primary
							label={t("catalog.importFolder")}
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
			<Heading title={t("catalog.addPublic")} />
			<Caption text={t("import.requirements")} />
			<View class="flex-row gap-2">
				<Action
					label={t("import.setup")}
					onPress={() => props.navigate({ name: "environment" })}
				/>
				<CreateTag created={tag.created} />
			</View>
			<Caption text={t("import.dataset")} />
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
				label={t("import.upstreamTasks")}
				testID="task-names"
				value={names()}
				lines={4}
				limit={13000}
				change={(v) => names.set(v)}
			/>
			<Caption text={t("import.upstreamHelp")} />
			<Action
				primary
				disabled={adding.busy() || !tag.selected() || !names().trim()}
				label={t("catalog.addPublic")}
				onPress={publish}
			/>
		</View>
	);
};

export { Drafts, ImportFolder, PublicSuite };
