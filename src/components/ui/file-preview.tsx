import { Editor } from "nsh/base";
import { t } from "nsh/i18n";
import { Caption } from "./controls";

/**
 * Let the native editor infer syntax from the path. A null preview is binary,
 * while an empty string represents a valid empty file.
 *
 * @example
 * <FilePreview path="main.py" text={source()} />
 */
const FilePreview = (props: {
	/** Path relative to the owning workspace. */
	path: string;
	/** Bounded preview supplied by the Rust service. */
	text: string | null;
}) => (
	<If when={props.text !== null} else={<Caption text={t("files.binary")} />}>
		<Editor
			readOnly
			softWrap
			value={props.text}
			language={props.path}
			accessibilityLabel={props.path}
			class="h-48 rounded-md border border-border text-foreground"
		/>
	</If>
);

export { FilePreview };
