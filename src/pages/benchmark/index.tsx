import { useQuery } from "~/hooks/use-query";
import { benchmarkDetail } from "~/queries/benchmark";
import { linkedSignal, Scroll, signal, Text, View } from "nsh";
import { AlertDialog, Button } from "nsh/base";
import { Icon } from "nsh-icon";
import { ChevronLeft } from "nsh-icon-lucide";
import { Benchmarks } from "theoria-native";
import { Action, Caption, Heading } from "~/components/ui/controls";
import { collapsed, refresh, Workspaces, workspace } from "~/stores/desktop";
import { report } from "~/utils/error";
import { t } from "nsh/i18n";
import { type Mount } from "~/types/navigation";
import { useOperation } from "~/hooks/use-benchmark";
import {
	type Case,
	type PageProps,
	type Detail,
	type Draft,
	type Navigate,
	type Screen,
	type Summary,
} from "~/types/benchmark";
import { AssetPreview } from "./components/fields";
import { Drafts, ImportFolder, PublicSuite } from "./components/import-suites";
import { Editor } from "./components/editor";
import { Configure, Environment } from "./components/setup";
import { Catalog } from "./components/catalog";

type MountedProps = PageProps & {
	/** Pinned version selected by a workspace. */
	mount: Mount;
};

/**
 * Pin the chosen version in one registered workspace.
 */
const MountPicker = (
	props: PageProps & {
		/** Published version to mount. */
		summary: Summary;
	},
) => {
	const saving = useOperation();
	const spaces = Workspaces();
	return (
		<View class="gap-4">
			<Heading
				title={t("benchmark.mountTitle", { name: props.summary.name })}
			/>
			<Caption
				text={
					spaces().length
						? t("benchmark.chooseWorkspace")
						: t("benchmark.workspaceRequired")
				}
			/>
			<View testID="mount-targets" class="gap-2">
				{spaces().map((item) => (
					<Action
						label={item.name}
						disabled={saving.busy()}
						onPress={() =>
							saving.run(
								() =>
									Benchmarks.mount(
										item.id,
										props.summary.id,
										props.summary.versionId,
									),
								(data) => {
									workspace.set(item.id);
									refresh();
									props.navigate({ name: "mounted", mount: data as Mount });
								},
							)
						}
					/>
				))}
			</View>
		</View>
	);
};

/**
 * Reveal expected answers and managed files only on request.
 */
const CaseInfo = (props: {
	/** Published read-only case. */
	item: Case;
}) => {
	const expanded = signal(false);
	const item = props.item;
	return (
		<View class="gap-2 p-4 border border-border rounded-xl">
			<Text class="text-base font-semibold text-foreground">{item.name}</Text>
			<Caption text={item.prompt} />
			<View class="flex-row items-center gap-2">
				<Action
					label={expanded() ? t("common.close") : t("benchmark.inspect")}
					onPress={() => expanded.set(!expanded())}
				/>
				<Caption
					text={t("benchmark.caseSummary", {
						minutes: item.timeoutMinutes,
						inputs: item.inputFiles.length,
						checks: item.checks.length,
					})}
				/>
			</View>
			{expanded() && (
				<View class="gap-2">
					{item.inputFiles.map((file) => (
						<AssetPreview file={file} />
					))}
					{item.checks.map((check) =>
						check.kind === "python" ? (
							<AssetPreview file={check.script} />
						) : (
							<Caption
								text={
									(check.kind === "answer"
										? t("benchmark.expectedAnswer")
										: check.kind + " · " + check.path) +
									("expected" in check ? "\n" + check.expected : "")
								}
							/>
						),
					)}
				</View>
			)}
		</View>
	);
};

/**
 * Offer editing for catalog entries and evaluation for attached versions.
 */
const Overview = (
	props: PageProps & {
		/** Published version to inspect. */
		detail: Detail;
		/** Present if opened in a workspace. */
		mount?: Mount;
	},
) => {
	const { detail, mount, navigate } = props;
	const { summary, document } = detail;
	const action = useOperation();
	const personal = summary.author === "myself";
	function update(data: unknown) {
		refresh();
		navigate({ name: "mounted", mount: data as Mount });
	}
	async function remove() {
		const result = await AlertDialog.show({
			title: mount
				? t("benchmark.confirmUnmount")
				: t("benchmark.confirmArchive"),
			actions: [
				{ id: "cancel", label: t("common.cancel"), role: "cancel" },
				{
					id: "remove",
					label: mount ? t("benchmark.unmount") : t("benchmark.archive"),
					role: "destructive",
				},
			],
		});
		if (result.action === "remove")
			action.run(
				() =>
					mount
						? Benchmarks.unmount(mount.workspaceId, mount.id)
						: Benchmarks.archive(summary.id),
				() => {
					refresh();
					navigate({ name: "catalog" });
				},
			);
	}
	return (
		<View class="gap-6">
			<View class="flex-row flex-wrap items-center justify-between gap-4">
				<View class="gap-2">
					<Text class="text-2xl font-semibold text-foreground">
						{document.name}
					</Text>
					<Caption
						text={
							t("benchmark.version", { version: detail.versionNumber }) +
							" · " +
							(personal ? t("catalog.myself") : t("catalog.platform"))
						}
					/>
				</View>
				<View class="flex-row flex-wrap gap-2">
					{mount ? (
						<View class="flex-row flex-wrap gap-2">
							{mount.versionId !== summary.versionId && (
								<Action
									label={t("benchmark.updateVersion", {
										version: summary.versionNumber,
									})}
									onPress={() =>
										action.run(
											() =>
												Benchmarks.updateMount(
													mount.workspaceId,
													mount.id,
													summary.versionId,
												),
											update,
										)
									}
								/>
							)}
							<Action
								label={mount.pinned ? t("common.unpin") : t("common.pin")}
								onPress={() =>
									action.run(
										() =>
											Benchmarks.pinMount(
												mount.workspaceId,
												mount.id,
												!mount.pinned,
											),
										update,
									)
								}
							/>
							<Action
								primary
								label={t("benchmark.configure")}
								onPress={() => navigate({ name: "configure", detail, mount })}
							/>
							<Action
								label={t("benchmark.unmount")}
								onPress={() => remove().catch(report)}
							/>
						</View>
					) : (
						!summary.archived && (
							<View class="flex-row flex-wrap gap-2">
								<Action
									label={personal ? t("common.edit") : t("benchmark.duplicate")}
									onPress={() =>
										action.run(
											() =>
												Benchmarks.saveDraft({
													benchmarkId: personal ? summary.id : null,
													document,
												}),
											(value) =>
												navigate({ name: "editor", draft: value as Draft }),
										)
									}
								/>
								{personal && (
									<Action
										label={t("benchmark.archive")}
										onPress={() => remove().catch(report)}
									/>
								)}
								<Action
									primary
									label={t("catalog.mount")}
									onPress={() => navigate({ name: "mount", summary })}
								/>
							</View>
						)
					)}
				</View>
			</View>
			<Caption text={document.description} />
			{document.source && <Caption text={document.source} />}
			{document.cases.map((item) => (
				<CaseInfo item={item} />
			))}
		</View>
	);
};

/**
 * Read the pinned version even when a newer catalog version is available.
 */
const Mounted = (props: MountedProps) => {
	const detail = useQuery(() =>
		benchmarkDetail(props.mount.benchmarkId, props.mount.versionId),
	);
	return (
		<View>
			{detail().data ? (
				<Overview
					mount={props.mount}
					detail={detail().data!}
					navigate={props.navigate}
				/>
			) : (
				<Caption text={t("common.loading")} />
			)}
		</View>
	);
};

/**
 * Open deep links from the sidebar and keep internal navigation local.
 */
const BenchmarkLibrary = (props: Partial<Pick<MountedProps, "mount">>) => {
	const screen = linkedSignal<Screen>(() =>
		props.mount ? { name: "mounted", mount: props.mount } : { name: "catalog" },
	);
	const navigate: Navigate = (next) => screen.set(next);
	function content(current: Screen) {
		switch (current.name) {
			case "drafts":
				return <Drafts navigate={navigate} />;
			case "editor":
				return <Editor draft={current.draft} navigate={navigate} />;
			case "public":
				return <PublicSuite navigate={navigate} />;
			case "import":
				return <ImportFolder navigate={navigate} />;
			case "environment":
				return <Environment />;
			case "configure":
				return <Configure mount={current.mount} detail={current.detail} />;
			case "mount":
				return <MountPicker summary={current.summary} navigate={navigate} />;
			case "mounted":
				return <Mounted mount={current.mount} navigate={navigate} />;
			case "overview":
				return <Overview detail={current.detail} navigate={navigate} />;
			case "catalog":
				return null;
		}
	}
	return (
		<View class="flex-1">
			{screen().name === "catalog" ? (
				<Catalog navigate={navigate} />
			) : (
				<View class="flex-1">
					<View
						class="h-11 shrink-0 justify-center border-b border-border"
						classList={{ "pl-[128px]": collapsed(), "pl-6": !collapsed() }}
					>
						<Button
							class="self-start flex-row items-center gap-1"
							onPress={() => navigate({ name: "catalog" })}
						>
							<Icon icon={ChevronLeft} />
							<Text class="text-sm text-foreground">{t("benchmark.back")}</Text>
						</Button>
					</View>
					<Scroll class="flex-1">
						<View class="w-full max-w-[960px] self-center p-10">
							{content(screen())}
						</View>
					</Scroll>
				</View>
			)}
		</View>
	);
};

export { BenchmarkLibrary };
