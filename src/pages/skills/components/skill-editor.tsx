import { signal, Scroll, View } from "nsh";
import { Input } from "nsh/base";
import { Skills } from "theoria-native";
import {
	Action,
	Caption,
	Field,
	Header,
	Heading,
} from "../../../components/ui/controls";
import { refresh } from "../../../stores/desktop";
import { report } from "../../../utils/error";
import { tr } from "../../../utils/i18n";
import type { Editor } from "../../../types/skill";

/**
 * Save the whole snapshot so switching tabs or editing Markdown never drops binary files.
 *
 * @example
 * <SkillEditor draft={draft} close={close} />
 */
const SkillEditor = (props: { draft: Editor; close: () => void }) => {
	const { id, document } = props.draft;
	const name = signal("");
	const description = signal("");
	const path = signal("SKILL.md");
	const content = signal(document?.files["SKILL.md"] ?? "");
	const busy = signal(false);
	const title = document
		? tr("Edit skill", "编辑技能")
		: tr("Create skill", "创建技能");
	const save = async () => {
		busy.set(true);
		try {
			if (document) {
				document.files[path()] = content();
				await Skills.save(document, id);
			} else {
				await Skills.create(name(), description(), content());
			}
			refresh();
			props.close();
		} catch (error) {
			report(error);
		} finally {
			busy.set(false);
		}
	};
	return (
		<View class="flex-1">
			<Header title={title} />
			<Scroll class="flex-1">
				<View class="p-6 gap-5">
					<Heading title={title} />
					<View class="gap-4 rounded-[12px] border border-border bg-card p-6">
						{document ? (
							<View class="flex-row flex-wrap gap-2">
								{Object.keys(document.files).map((file) => (
									<Action
										label={file}
										primary={path() === file}
										onPress={() => {
											document.files[path()] = content();
											path.set(file);
											content.set(document.files[file]);
										}}
									/>
								))}
							</View>
						) : (
							<View class="gap-3">
								<Caption text={tr("Skill name", "技能名称")} />
								<Field
									testID="skill-name"
									value={name()}
									onChange={name.set}
									placeholder={tr("Skill name", "技能名称")}
								/>
								<Caption text={tr("Description", "描述")} />
								<Input
									testID="skill-description"
									value={description()}
									onChange={(e) => description.set(e.value)}
									multiline
									class="h-24 rounded-md border border-input px-3 py-2 text-sm text-foreground focus:border-primary"
								/>
							</View>
						)}
						<Caption text={tr("Main content", "主要内容")} />
						<Input
							testID="skill-content"
							value={content()}
							onChange={(e) => content.set(e.value)}
							multiline
							class="h-72 rounded-md border border-input px-3 py-2 text-sm text-foreground focus:border-primary"
						/>
						<View class="flex-row justify-end gap-2">
							<Action
								label={tr("Cancel", "取消")}
								disabled={busy()}
								onPress={props.close}
							/>
							<Action
								label={tr("Save", "保存")}
								disabled={busy()}
								primary
								onPress={save}
							/>
						</View>
					</View>
				</View>
			</Scroll>
		</View>
	);
};

export { SkillEditor };
