import { type JSX, reduceMotion, Text, View } from "nsh";
import { Button, Dialog } from "nsh/base";
import { Icon } from "nsh-icon";
import { X } from "nsh-icon-lucide";
import { Caption } from "./controls";
import { tr } from "../../utils/i18n";

type ModalProps = {
	/**
	 * Accessible title of the form.
	 */
	title: string;
	/**
	 * Optional explanation below the title.
	 */
	description?: string;
	/**
	 * Keep the dialog open until the mutation finishes.
	 */
	busy?: boolean;
	/**
	 * Return focus to the trigger.
	 */
	close: () => void;
	/**
	 * Form fields and optional footer.
	 */
	children: JSX.Element;
};

/**
 * Center a short form and keep native focus and dismissal behavior.
 *
 * @example
 * <Modal title="Search" close={close}><SearchForm /></Modal>
 */
const Modal = (props: ModalProps) => (
	<Dialog
		open
		animation={reduceMotion() ? "none" : "fade"}
		accessibilityLabel={props.title}
		accessibilityDescription={props.description}
		onOpenChange={({ open }) => {
			if (!open) props.close();
		}}
		closeOnBackdropPress={!props.busy}
		closeOnEscape={!props.busy}
		backdropClass="bg-black/30"
		class="m-auto w-[464px] max-w-full gap-3 rounded-2xl border border-border bg-background p-6 text-foreground shadow-lg"
	>
		<View class="flex-row items-center gap-3">
			<Text role="header" class="flex-1 text-[20px] font-semibold">
				{props.title}
			</Text>
			<Button
				disabled={props.busy}
				accessibilityLabel={tr("Close", "关闭")}
				onPress={props.close}
				class="rounded-md p-1 text-muted-foreground hover:bg-muted focus-visible:bg-sidebar-accent"
			>
				<Icon icon={X} size={16} />
			</Button>
		</View>
		<If when={props.description}>
			{(message) => <Caption text={message()} />}
		</If>
		{props.children}
	</Dialog>
);

export type { ModalProps };
export { Modal };
