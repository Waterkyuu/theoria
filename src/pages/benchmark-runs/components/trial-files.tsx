import { signal, Text, View } from "nsh";
import { Benchmarks } from "theoria-native";
import { Action, Caption } from "../../../components/ui/controls";
import { tr } from "../../../utils/i18n";
import { useOperation } from "../../../hooks/use-benchmark";

type Artifact = {
	/**
	 * Path relative to the trial workspace.
	 */
	path: string;
	/**
	 * Type of file change.
	 */
	change: string;
	/**
	 * File size in bytes.
	 */
	sizeBytes: number;
};
type Preview = Pick<Artifact, "path"> & {
	/**
	 * Bounded UTF-8 preview for text files.
	 */
	text: string | null;
	/**
	 * Preview omitted trailing content.
	 */
	truncated: boolean;
};

/**
 * Files remain local. The bridge sends a bounded preview only after selection.
 */
const TrialFiles = (props: {
	/**
	 * Task identifier.
	 */
	task: string;
	/**
	 * Finished trial identifier.
	 */
	trial: string;
}) => {
	const files = signal<Artifact[]>(),
		preview = signal<Preview>();
	const open = useOperation();
	return (
		<View class="gap-2">
			<Action
				label={tr("Inspect files", "查看文件")}
				disabled={open.busy()}
				onPress={() =>
					open.run(
						() => Benchmarks.artifacts(props.task, props.trial),
						(data) => files.set(data as Artifact[]),
					)
				}
			/>
			{files()?.length === 0 && (
				<Caption text={tr("No file changes.", "文件没有变化。")} />
			)}
			{files()?.map((file) => (
				<Action
					label={
						file.path + " · " + file.change + " · " + file.sizeBytes + " bytes"
					}
					disabled={file.change === "deleted" || open.busy()}
					onPress={() =>
						open.run(
							() =>
								Benchmarks.artifactPreview(props.task, props.trial, file.path),
							(value) => preview.set(value as Preview),
						)
					}
				/>
			))}
			<If when={preview()}>
				{(data) => (
					<View class="gap-2">
						<Caption
							text={
								data().path +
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

export { TrialFiles };
