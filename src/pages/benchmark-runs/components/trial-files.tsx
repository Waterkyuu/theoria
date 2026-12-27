import { FilePreview } from "~/components/ui/file-preview";
import { signal, View } from "nsh";
import { Benchmarks } from "theoria-native";
import { Action, Caption } from "~/components/ui/controls";
import { t } from "nsh/i18n";
import { useOperation } from "~/hooks/use-benchmark";

import type {
	BenchmarkArtifactFile as Artifact,
	ArtifactPreview as Preview,
} from "theoria-native";

/**
 * Files remain local. The bridge sends a bounded preview only after selection.
 */
const TrialFiles = (props: {
	/** Task identifier. */
	task: string;
	/** Finished trial identifier. */
	trial: string;
}) => {
	const files = signal<Artifact[]>(),
		preview = signal<Preview>();
	const open = useOperation();
	return (
		<View class="gap-2">
			<Action
				label={t("files.inspect")}
				disabled={open.busy()}
				onPress={() =>
					open.run(
						() => Benchmarks.artifacts(props.task, props.trial),
						(data) => files.set(data),
					)
				}
			/>
			{files()?.length === 0 && <Caption text={t("files.noChanges")} />}
			{files()?.map((file) => (
				<Action
					label={
						file.path +
						" · " +
						file.change +
						" · " +
						t("files.size", { count: file.sizeBytes })
					}
					disabled={file.change === "deleted" || open.busy()}
					onPress={() =>
						open.run(
							() =>
								Benchmarks.artifactPreview(props.task, props.trial, file.path),
							(value) => preview.set(value),
						)
					}
				/>
			))}
			<If when={preview()}>
				{(data) => (
					<View class="gap-2">
						<Caption
							text={
								data().path + (data().truncated ? t("files.truncated") : "")
							}
						/>
						<FilePreview path={data().path} text={data().text} />
					</View>
				)}
			</If>
		</View>
	);
};

export { TrialFiles };
