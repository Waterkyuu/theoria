import { type JSX, Text, View } from "nsh";
import { Button, Input } from "nsh/base";
import { collapsed } from "../../stores/desktop";

type ActionProps = {
	/**
	 * Visible command.
	 */
	label: string;
	/**
	 * Activation handler.
	 */
	onPress: () => void;
	/**
	 * Emphasize the main form action.
	 */
	primary?: boolean;
	/**
	 * Block duplicate requests while submitting.
	 */
	disabled?: boolean;
};

type FieldProps = {
	/**
	 * Text owned by the current form.
	 */
	value: string;
	/**
	 * Hint for empty inputs.
	 */
	placeholder: string;
	/**
	 * Push native edits into the owning form.
	 */
	onChange: (value: string) => void;
	/**
	 * Stable handle for interaction tests.
	 */
	testID?: string;
};

/**
 * Leave room for window controls when the sidebar is hidden.
 *
 * @example
 * <Header title="Skills" />
 */
const Header = (props: {
	/**
	 * Current page title.
	 */
	title: string;
	/**
	 * Page-specific commands.
	 */
	trailing?: JSX.Element;
}) => (
	<View
		desktop={{ windowDrag: true }}
		class="h-11 shrink-0 flex-row items-center justify-between border-b border-border pr-6"
		classList={{ "pl-[128px]": collapsed(), "pl-6": !collapsed() }}
	>
		<Text class="flex-1 truncate text-sm font-medium text-secondary-foreground">
			{props.title}
		</Text>
		{props.trailing}
	</View>
);

/**
 * Keep primary and secondary commands the same size during submission.
 *
 * @example
 * <Action label="Save" primary onPress={save} />
 */
const Action = (props: ActionProps) => (
	<Button
		disabled={props.disabled}
		onPress={props.onPress}
		class="items-center justify-center rounded-md border px-3 py-2 transition-opacity duration-150 motion-reduce:transition-none active:opacity-65 disabled:opacity-40"
		classList={{
			"border-primary bg-primary hover:opacity-85": props.primary,
			"border-border bg-background hover:bg-muted": !props.primary,
		}}
	>
		<Text
			class="text-sm"
			classList={{
				"font-medium text-primary-foreground": props.primary,
				"text-foreground": !props.primary,
			}}
		>
			{props.label}
		</Text>
	</Button>
);

/**
 * Give native single-line inputs a consistent focus indicator.
 *
 * @example
 * <Field placeholder="Name" value={name()} onChange={name.set} />
 */
const Field = (props: FieldProps) => (
	<Input
		testID={props.testID}
		value={props.value}
		placeholder={props.placeholder}
		onChange={(e) => props.onChange(e.value)}
		class="rounded-md border border-input px-3 py-2 text-sm text-foreground focus:border-primary"
	/>
);

/**
 * Keep section titles on a consistent baseline across native system fonts.
 *
 * @example
 * <Heading title="Settings" />
 */
const Heading = (props: { title: string }) => (
	<Text class="text-[28px] leading-[34px] font-semibold text-foreground">
		{props.title}
	</Text>
);

/**
 * Distinguish supporting copy from primary labels.
 *
 * @example
 * <Caption text={status()} />
 */
const Caption = (props: { text: string }) => (
	<Text class="text-sm text-muted-foreground">{props.text}</Text>
);

export { Action, Caption, Field, Header, Heading };
