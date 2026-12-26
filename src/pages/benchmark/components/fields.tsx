import { signal, Text, View, type Signal } from "nsh";
import { Button, Input, Popover, Select } from "nsh/base";
import { Icon } from "nsh-icon";
import {
	AlarmClock,
	Archive,
	BookOpen,
	Bug,
	ChevronDown,
	Clock,
	Code,
	Database,
	FileCheck,
	Folder,
	FolderTree,
	Globe,
	Rocket,
	Tag as TagIcon,
	Target,
	Terminal,
} from "nsh-icon-lucide";
import { Benchmarks } from "theoria-native";
import { Action, Caption } from "../../../components/ui/controls";
import { tr } from "../../../utils/i18n";
import { useOperation } from "../../../hooks/use-benchmark";
import { type Asset, type Tag } from "../../../types/benchmark";

type InputProps = {
	/**
	 * Visible field name.
	 */
	label: string;
	/**
	 * Text owned by this form.
	 */
	value: string;
	/**
	 * Store a native edit.
	 */
	change: (value: string) => void;
	/**
	 * Stable interaction selector.
	 */
	testID?: string;
	/**
	 * Input character limit.
	 */
	limit?: number;
	/**
	 * Visible rows for a multiline input.
	 */
	lines?: number;
};

type Preview = {
	/**
	 * Text prefix, absent for binary files.
	 */
	text: string | null;
	/**
	 * Whether the text omits trailing bytes.
	 */
	truncated: boolean;
	/**
	 * Full file size before truncation.
	 */
	sizeBytes: number;
};

type TagProps = {
	/**
	 * Available classifications.
	 */
	tags: Tag[];
	/**
	 * Classification selected for the current draft.
	 */
	selected: Signal<string | null>;
};

const icons: Record<string, string> = {
	Code,
	Alarm: AlarmClock,
	Archive,
	BookOpen,
	Bug,
	Clock,
	Database,
	FileCheck,
	Folder,
	FolderTree,
	Globe,
	Rocket,
	Tag: TagIcon,
	Terminal,
	Target,
};
/**
 * Keep imported names within the approved Lucide set.
 */
const tagIcon = (name: string) =>
	Object.hasOwn(icons, name) ? icons[name] : TagIcon;

/**
 * Bind single-line and multiline fields to their draft values.
 */
const Labeled = (props: InputProps) => (
	<View class="gap-2">
		<Text class="text-sm text-foreground">{props.label}</Text>
		<Input
			class="rounded-lg border border-border px-3 py-2 text-sm text-foreground focus:border-primary"
			classList={{
				"h-[39px]": !props.lines,
				"h-[60px]": props.lines === 2,
				"h-[81px]": props.lines === 3,
				"h-[102px]": props.lines === 4,
			}}
			multiline={!!props.lines}
			maxLength={props.limit}
			testID={props.testID}
			accessibilityLabel={props.label}
			value={props.value}
			onChange={(event) => props.change(event.value)}
		/>
	</View>
);

/**
 * Choose a local name and a bundled Lucide icon.
 */
const CreateTag = (props: {
	/**
	 * Select the newly saved classification.
	 */
	created: (tag: Tag) => void;
}) => {
	const open = signal(false),
		name = signal(""),
		icon = signal("Code");
	const create = useOperation();
	return (
		<Popover
			open={open()}
			onOpenChange={(e) => open.set(e.open)}
			align="end"
			offset={6}
			trigger={
				<Button class="rounded-full border border-border h-8 px-3 justify-center hover:bg-muted active:opacity-70">
					<Text class="text-sm font-medium text-foreground">
						{tr("Create tag", "创建标签")}
					</Text>
				</Button>
			}
		>
			<View class="gap-3 p-5 w-[300px] rounded-xl bg-background border border-border shadow-lg">
				<Labeled
					testID="tag-name"
					label={tr("Tag name", "标签名称")}
					value={name()}
					change={(v) => name.set(v)}
					limit={40}
				/>
				<View class="flex-row flex-wrap gap-2">
					{Object.keys(icons).map((key) => (
						<Button
							accessibilityLabel={key}
							class="size-10 rounded-lg items-center justify-center hover:bg-muted"
							classList={{
								"border border-foreground bg-muted": icon() === key,
							}}
							onPress={() => icon.set(key)}
						>
							<Icon icon={icons[key]} size={18} />
						</Button>
					))}
				</View>
				<Action
					primary
					disabled={create.busy() || !name().trim()}
					label={tr("Confirm", "确认")}
					onPress={() =>
						create.run(
							() => Benchmarks.createTag(name(), icon()),
							(row) => {
								props.created(row as Tag);
								name.set("");
								open.set(false);
							},
						)
					}
				/>
			</View>
		</Popover>
	);
};

/**
 * Select a classification without changing the saved draft until submission.
 */
const Tags = (props: TagProps) => (
	<View class="w-full max-w-96 gap-2">
		<Text class="text-sm text-foreground">{tr("Tag", "标签")}</Text>
		<Select
			items={props.tags.map((tag) => ({ title: tag.name, value: tag.id }))}
			value={props.selected()}
			accessibilityLabel={tr("Tag", "标签")}
			onChange={(e) => props.selected.set(e.value)}
			popupClass="bg-background border border-border rounded-xl p-1 shadow-lg"
			itemClass="h-9 px-3 rounded-lg text-sm text-foreground hover:bg-muted active:bg-muted"
			trigger={
				<View class="h-10 rounded-lg border border-border flex-row items-center justify-between px-3">
					<Text class="text-sm text-foreground">
						{props.tags.find((tag) => tag.id === props.selected())?.name ??
							tr("Choose a tag", "选择标签")}
					</Text>
					<Icon icon={ChevronDown} />
				</View>
			}
		/>
	</View>
);

/**
 * Fetch file content only on the first expansion.
 */
const AssetPreview = (props: {
	/**
	 * Managed file to preview.
	 */
	file: Asset;
}) => {
	const open = signal(false);
	const file = signal<Preview>();
	const load = useOperation();
	const toggle = () => {
		open.set(!open());
		if (open() && !file())
			load.run(
				() => Benchmarks.assetPreview(props.file.assetId),
				(value) => file.set(value as Preview),
			);
	};
	return (
		<View class="gap-2">
			<Action label={props.file.path} onPress={toggle} />
			<If when={open() ? file() : undefined}>
				{(data) => (
					<View class="gap-1">
						<Caption
							text={
								data().sizeBytes +
								" bytes" +
								(data().truncated ? tr(" · Truncated", " · 已截断") : "")
							}
						/>
						<Text class="text-sm text-foreground">
							{data().text ?? tr("Binary file", "二进制文件")}
						</Text>
					</View>
				)}
			</If>
		</View>
	);
};

export { Labeled, Tags, CreateTag, AssetPreview, tagIcon };
