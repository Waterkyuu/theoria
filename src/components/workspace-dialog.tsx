import { computed, signal, Text, View } from "nsh";
import { Button, Tab, Tabs } from "nsh/base";
import { FileDialog } from "nsh/desktop";
import { Icon } from "nsh-icon";
import { FolderOpen } from "nsh-icon-lucide";
import { Shell } from "theoria-native";
import { Action, Field } from "./ui/controls";
import { page, refresh, workspace } from "../stores/desktop";
import { report } from "../utils/error";
import { tr } from "../utils/i18n";
import { Modal, type ModalProps } from "./ui/modal";

type Edit =
	| {
			/**
			 * A new workspace starts with a blank name and managed storage.
			 */
			type: "create";
	  }
	| {
			/**
			 * Action chosen in the item menu.
			 */
			type: "rename" | "remove";
			/**
			 * Stable item identifier at the time the menu opened.
			 */
			id: string;
			/**
			 * Original label used for the title and destructive confirmation.
			 */
			name: string;
			/**
			 * Storage ownership determines the cleanup and confirmation requirements.
			 */
			kind: "managed" | "external" | "task";
	  };

type WorkspaceDialogProps = Pick<ModalProps, "close"> & {
	/**
	 * Navigation item selected for editing.
	 */
	edit: Edit;
	/**
	 * Reset the task composer to the specified workspace.
	 */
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
			title: tr("New workspace", "新建工作区"),
			description: tr(
				"Choose a Workspace source and set its name",
				"选择工作区来源并设置名称",
			),
			label: tr("Create", "创建"),
			field: tr("Workspace name", "工作区名称"),
		};
	}
	if (edit.type === "rename") {
		return {
			title:
				edit.kind === "task"
					? tr("Rename Task", "重命名任务")
					: tr("Rename Workspace", "重命名工作区"),
			description: tr("Set a new name for “{}”.", "为“{}”设置新名称").replace(
				"{}",
				edit.name,
			),
			label: tr("Save", "保存"),
			field:
				edit.kind === "task"
					? tr("Task name", "任务名称")
					: tr("Workspace name", "工作区名称"),
		};
	}
	if (edit.kind === "task") {
		return {
			title: tr("Delete Task?", "删除任务？"),
			description: tr(
				"“{}”, its isolated run directories, and result files will be permanently deleted. This cannot be undone.",
				"“{}”及其隔离运行目录和结果文件会被永久删除，此操作无法撤销",
			).replace("{}", edit.name),
			label: tr("Delete Task", "删除任务"),
		};
	}
	const managed = edit.kind === "managed";
	return {
		title: tr("Remove Workspace?", "移除工作区？"),
		description: (managed
			? tr(
					"Tasks, Skill mounts, and the platform-managed template directory for “{}” will be permanently deleted. Enter the Workspace name to confirm.",
					"“{}”的任务、技能挂载和平台托管模板目录都会被永久删除。请输入工作区名称确认",
				)
			: tr(
					"Tasks and Skill mounts for “{}” will be deleted. The original local folder will not be changed or deleted.",
					"“{}”的任务和技能挂载会被删除，本地原文件夹不会被修改或删除",
				)
		).replace("{}", edit.name),
		label: tr("Remove Workspace", "移除工作区"),
		field: managed
			? tr("Enter {} to confirm", "输入 {} 以确认").replace("{}", edit.name)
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
				title: tr("Choose a Workspace folder", "选择 Workspace 文件夹"),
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
					? tr(
							"Workspace creation failed. Check the name and folder path",
							"创建工作区失败，请检查名称和目录路径",
						)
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
				<Text class="text-sm">{tr("Workspace source", "工作区来源")}</Text>
				<Tabs
					class="flex-row rounded-[10px] bg-muted p-1"
					accessibilityLabel={tr("Workspace source", "工作区来源")}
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
										? tr("Import local", "导入本地")
										: tr("Platform managed", "平台托管")}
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
				<Text class="text-sm">{tr("Source folder", "源文件夹")}</Text>
				<Button
					class="h-9 flex-row items-center gap-2 rounded-lg border border-border px-3 hover:bg-muted"
					onPress={chooseFolder}
				>
					<Icon icon={FolderOpen} size={16} />
					<Text class="flex-1 truncate text-sm">
						{folder() ?? tr("Choose local folder", "选择本地文件夹")}
					</Text>
				</Button>
			</If>
			<If when={error()}>
				<Text class="text-sm text-destructive">{error()}</Text>
			</If>
			<View class="mt-2 flex-row justify-end gap-2">
				<Action
					label={tr("Cancel", "取消")}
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
