import { Text } from "nsh";
import { Radio, RadioGroup } from "nsh/base";
import { Icon } from "nsh-icon";
import { CircleCheck } from "nsh-icon-lucide";

type PermissionProps<T extends string> = {
	/** Group label placed above the available settings. */
	title: string;
	/** Selected policy identifier for this group. */
	selected: T;
	/** Native policy identifiers paired with localized labels. */
	values: [T, string][];
	/** Change only the current policy group. */
	choose: (value: T) => void;
};

/**
 * Keep both permission groups visible while the user adjusts either policy.
 *
 * @example
 * <Permission title="Access" selected={files()} values={options} choose={files.set} />
 */
const Permission = <T extends string>(props: PermissionProps<T>) => {
	return (
		<RadioGroup axis="vertical" accessibilityLabel={props.title} class="gap-1">
			<Text class="px-3 pt-1 text-[11px] text-muted-foreground">
				{props.title.toUpperCase()}
			</Text>
			<Each of={props.values} key="index">
				{(row) => (
					<Radio
						checked={props.selected === row()[0]}
						accessibilityLabel={row()[1]}
						class="flex-row items-center rounded-md px-3 py-2 hover:bg-muted"
						onChange={() => props.choose(row()[0])}
					>
						<Text class="flex-1 text-sm text-foreground">{row()[1]}</Text>
						<If when={props.selected === row()[0]}>
							<Icon icon={CircleCheck} size={16} class="text-foreground" />
						</If>
					</Radio>
				)}
			</Each>
		</RadioGroup>
	);
};

export { Permission };
