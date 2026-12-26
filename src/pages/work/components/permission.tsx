import { Text, View } from "nsh";
import { Button } from "nsh/base";
import { Icon } from "nsh-icon";
import { CircleCheck } from "nsh-icon-lucide";

type PermissionProps = {
	/**
	 * Group label placed above the available settings.
	 */
	title: string;
	/**
	 * Selected policy identifier for this group.
	 */
	selected: string;
	/**
	 * Native policy identifiers paired with localized labels.
	 */
	values: [string, string][];
	/**
	 * Change only the current policy group.
	 */
	choose: (value: string) => void;
};

/**
 * Keep both permission groups visible while the user adjusts either policy.
 *
 * @example
 * <Permission title="Access" selected={files()} values={options} choose={files.set} />
 */
const Permission = (props: PermissionProps) => {
	return (
		<View class="gap-1">
			<Text class="px-3 pt-1 text-[11px] text-muted-foreground">
				{props.title.toUpperCase()}
			</Text>
			<Each of={props.values} key="index">
				{(row) => (
					<Button
						class="flex-row items-center rounded-md px-3 py-2 hover:bg-muted"
						onPress={() => props.choose(row()[0])}
					>
						<Text class="flex-1 text-sm text-foreground">{row()[1]}</Text>
						<If when={props.selected === row()[0]}>
							<Icon icon={CircleCheck} size={16} class="text-foreground" />
						</If>
					</Button>
				)}
			</Each>
		</View>
	);
};

export { Permission };
