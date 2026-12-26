import { useQuery } from "~/hooks/use-query";
import { benchmarkDetail } from "~/queries/benchmark";
import { linkedSignal, Scroll, signal, Text, View } from "nsh";
import { AlertDialog, Button } from "nsh/base";
import { Icon } from "nsh-icon";
import { ChevronLeft } from "nsh-icon-lucide";
import { Benchmarks } from "theoria-native";
import { Action, Caption, Heading } from "../../components/ui/controls";
import {
	collapsed,
	refresh,
	Workspaces,
	workspace,
} from "../../stores/desktop";
import { report } from "../../utils/error";
import { tr } from "../../utils/i18n";
import { type Mount } from "../../types/navigation";
import { useOperation } from "../../hooks/use-benchmark";
import {
	type Case,
	type PageProps,
	type Detail,
	type Draft,
	type Navigate,
	type Screen,
	type Summary,
} from "../../types/benchmark";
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
			<Heading title={tr("Mount ", "挂载 ") + props.summary.name} />
			<Caption
				text={
					spaces().length
						? tr("Choose a workspace", "选择工作区")
						: tr(
								"Create a workspace from the sidebar first.",
								"请先在侧边栏创建工作区。",
							)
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
					label={expanded() ? tr("Close", "关闭") : tr("Inspect", "查看")}
					onPress={() => expanded.set(!expanded())}
				/>
				<Caption
					text={
						item.timeoutMinutes +
						" min · " +
						item.inputFiles.length +
						tr(" inputs · ", " 个输入文件 · ") +
						item.checks.length +
						tr(" checks", " 项校验")
					}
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
										? tr("Expected answer", "预期答案")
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
				? tr(
						"Unmount this benchmark? Existing evaluation results are kept.",
						"取消挂载此 Benchmark？已有评测结果会保留。",
					)
				: tr(
						"Archive this benchmark? Existing mounts and results remain available.",
						"归档此 Benchmark？已有挂载和结果仍可访问。",
					),
			actions: [
				{ id: "cancel", label: tr("Cancel", "取消"), role: "cancel" },
				{
					id: "remove",
					label: mount ? tr("Unmount", "取消挂载") : tr("Archive", "归档"),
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
							tr("Version ", "版本 ") +
							detail.versionNumber +
							" · " +
							(personal ? tr("MySelf", "本人") : tr("Platform", "平台"))
						}
					/>
				</View>
				<View class="flex-row flex-wrap gap-2">
					{mount ? (
						<View class="flex-row flex-wrap gap-2">
							{mount.versionId !== summary.versionId && (
								<Action
									label={
										tr("Update to version ", "更新到版本 ") +
										summary.versionNumber
									}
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
								label={
									mount.pinned ? tr("Unpin", "取消置顶") : tr("Pin", "置顶")
								}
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
								label={tr("Configure evaluation", "配置评测")}
								onPress={() => navigate({ name: "configure", detail, mount })}
							/>
							<Action
								label={tr("Unmount", "取消挂载")}
								onPress={() => remove().catch(report)}
							/>
						</View>
					) : (
						!summary.archived && (
							<View class="flex-row flex-wrap gap-2">
								<Action
									label={
										personal ? tr("Edit", "编辑") : tr("Duplicate", "创建副本")
									}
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
										label={tr("Archive", "归档")}
										onPress={() => remove().catch(report)}
									/>
								)}
								<Action
									primary
									label={tr("Mount", "挂载")}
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
				<Caption text={tr("Loading…", "加载中…")} />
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
							<Text class="text-sm text-foreground">
								{tr("Back to benchmarks", "返回 Benchmark")}
							</Text>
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
