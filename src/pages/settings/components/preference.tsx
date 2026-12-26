import { Text, View } from "nsh";
import { Menu } from "nsh/desktop";
import { Button } from "nsh/base";
import { Icon } from "nsh-icon";
import { ChevronDown } from "nsh-icon-lucide";
import { report } from "../../../utils/error";

type PreferenceProps = {
	/**
	 * Setting name.
	 */
	title: string;
	/**
	 * How the setting affects the app.
	 */
	description: string;
	/**
	 * Selected key in the native menu.
	 */
	value: string;
	/**
	 * Localized menu labels keyed by persisted value.
	 */
	options: Record<string, string>;
	/**
	 * Persist before showing the new selection.
	 */
	select: (key: string) => Promise<void>;
};

/**
 * Native checkmarks follow the saved value even if a write fails.
 *
 * @example
 * <Preference title="Theme" description={help} options={modes} value={mode()} select={save} />
 */
const Preference = (props: PreferenceProps) => (
	<View class="flex-row items-center justify-between gap-4 p-6">
		<View class="flex-1 max-w-[512px] gap-1">
			<Text class="text-[16px] leading-6 font-semibold">{props.title}</Text>
			<Text class="text-sm leading-5 text-secondary-foreground">
				{props.description}
			</Text>
		</View>
		<Button
			class="h-9 w-36 flex-row items-center justify-between rounded-[8px] border border-border bg-background px-3 hover:bg-muted active:opacity-70"
			onPress={() =>
				Menu.popup(
					Object.entries(props.options).map(([key, label]) => ({
						label,
						checked: key === props.value,
						onSelect: () => props.select(key).catch(report),
					})),
				).catch(report)
			}
		>
			<Text class="text-sm font-medium">{props.options[props.value]}</Text>
			<Icon icon={ChevronDown} class="text-accent-foreground" />
		</Button>
	</View>
);

export { Preference };
