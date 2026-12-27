import { computed, signal, Text, View } from "nsh";
import { Button, Tab, Tabs } from "nsh/base";
import { FileDialog } from "nsh/desktop";
import { Icon } from "nsh-icon";
import { FolderOpen } from "nsh-icon-lucide";
import { Shell } from "theoria-native";
import { Action, Field } from "./ui/controls";
import { page, refresh, workspace } from "~/stores/desktop";
import { report } from "~/utils/error";
import { t } from "nsh/i18n";
import { Modal, type ModalProps } from "./ui/modal";

type Edit =
	| {
			/** A new workspace starts with a blank name and managed storage. */
			type: "create";
	  }
	| {
			/** Action chosen in the item menu. */
			type: "rename" | "remove";
			/** Stable item identifier at the time the menu opened. */
			id: string;
			/** Original label used for the title and destructive confirmation. */
			name: string;
			/** Storage ownership determines the cleanup and confirmation requirements. */
			kind: "managed" | "external" | "task";
	  };

type WorkspaceDialogProps = Pick<ModalProps, "close"> & {
	/** Navigation item selected for editing. */
	edit: Edit;
	/** Reset the task composer to the specified workspace. */
	compose: (id: string | null) => void;
};

/**
 * Explain which local files the requested action will affect.
 *
 * @example
 * dialogCopy({ type: "create" })
 */
const dialogCopy = (edit: Edit) => {
	if (edit.type === "create") {
		return {
			title: t("workspace.new"),
			description: t("workspace.description"),
			label: t("workspace.create"),
			field: t("workspace.name"),
		};
	}
	if (edit.type === "rename") {
		return {
			title:
				edit.kind === "task"
					? t("workspace.renameTask")
					: t("workspace.rename"),
			description: t("workspace.renameDescription", { name: edit.name }),
			label: t("workspace.save"),
			field:
				edit.kind === "task" ? t("workspace.taskName") : t("workspace.name"),
		};
	}
	if (edit.kind === "task") {
		return {
			title: t("workspace.deleteTaskTitle"),
			description: t("workspace.deleteTaskDescription", { name: edit.name }),
			label: t("workspace.deleteTask"),
		};
	}
	const managed = edit.kind === "managed";
	return {
		title: t("workspace.removeTitle"),
		description: managed
			? t("workspace.removeManaged", { name: edit.name })
			: t("workspace.removeExternal", { name: edit.name }),
		label: t("workspace.remove"),
		field: managed
			? t("workspace.confirmation", { name: edit.name })
			: undefined,
	};
};

/**
 * One draft per modal. A managed template can only be removed after confirming
 * its name. A local folder registration never authorizes deleting user files.
 *
 * @example
 * <WorkspaceDialog edit={current} close={close} compose={compose} />
 */
const WorkspaceDialog = (props: WorkspaceDialogProps) => {
	const edit = props.edit;
	const copy = computed(() => dialogCopy(edit));
	const value = signal(edit.type === "rename" ? edit.name : "");
	const external = signal(false);
	const folder = signal<string | null>(null);
	const busy = signal(false);
	const error = signal("");
	const disabled = computed(() => {
		if (busy()) return true;
		if (edit.type === "remove")
			return edit.kind === "managed" && value() !== edit.name;
		return external() ? !folder() : !value().trim();
	});

	/**
	 * Keep the previous selection when the user cancels the system picker.
	 */
	const chooseFolder = async () => {
		try {
			const chosen = await FileDialog.openFolder({
				title: t("workspace.chooseFolder"),
			});
			if (chosen) folder.set(chosen);
		} catch (reason) {
			report(reason);
		}
	};

	/**
	 * Submit once and update the current route only after durable changes.
	 */
	const save = async () => {
		if (disabled()) return;
		busy.set(true);
		error.set("");
		try {
			if (edit.type === "create") {
				const id = await Shell.createWorkspace(
					value().trim(),
					external() ? folder() : null,
				);
				props.compose(id);
			} else if (edit.type === "rename") {
				if (edit.kind === "task")
					await Shell.renameTask(edit.id, value().trim());
				else await Shell.renameWorkspace(edit.id, value().trim());
			} else if (edit.kind === "task") {
				await Shell.deleteTask(edit.id);
				if (page().id === edit.id) props.compose(workspace());
			} else {
				await Shell.removeWorkspace(edit.id, value());
				if (workspace() === edit.id) props.compose(null);
			}
			refresh();
			props.close();
		} catch (reason) {
			busy.set(false);
			error.set(
				edit.type === "create"
					? t("workspace.createFailed")
					: reason instanceof Error
						? reason.message
						: String(reason),
			);
		}
	};

	return (
		<Modal
			title={copy().title}
			description={copy().description}
			busy={busy()}
			close={props.close}
		>
			<If when={edit.type === "create"}>
				<Text class="text-sm">{t("workspace.source")}</Text>
				<Tabs
					class="flex-row rounded-[10px] bg-muted p-1"
					accessibilityLabel={t("workspace.source")}
				>
					<Each of={[true, false]}>
						{(local) => (
							<Tab
								selected={external() === local()}
								onPress={() => external.set(local())}
								class="h-8 flex-1 items-center justify-center rounded-md text-muted-foreground hover:text-foreground selected:bg-background selected:text-foreground focus-visible:bg-sidebar-accent"
							>
								<Text class="text-sm">
									{local()
										? t("workspace.importLocal")
										: t("workspace.managed")}
								</Text>
							</Tab>
						)}
					</Each>
				</Tabs>
			</If>
			<If when={copy().field}>
				{(field) => (
					<View class="gap-1">
						<Text class="text-sm">{field()}</Text>
						<Field
							value={value()}
							onChange={value.set}
							placeholder={field()}
							testID="workspace-name"
						/>
					</View>
				)}
			</If>
			<If when={external()}>
				<Text class="text-sm">{t("workspace.sourceFolder")}</Text>
				<Button
					class="h-9 flex-row items-center gap-2 rounded-lg border border-border px-3 hover:bg-muted"
					onPress={chooseFolder}
				>
					<Icon icon={FolderOpen} size={16} />
					<Text class="flex-1 truncate text-sm">
						{folder() ?? t("workspace.chooseLocal")}
					</Text>
				</Button>
			</If>
			<If when={error()}>
				<Text class="text-sm text-destructive">{error()}</Text>
			</If>
			<View class="mt-2 flex-row justify-end gap-2">
				<Action
					label={t("common.cancel")}
					onPress={props.close}
					disabled={busy()}
				/>
				<Action
					label={copy().label}
					primary
					disabled={disabled()}
					onPress={save}
				/>
			</View>
		</Modal>
	);
};

export type { Edit };

export { WorkspaceDialog };
