import { signal, Scroll, Text, View } from "nsh";
import { Editor, Input, Tabs, Tab } from "nsh/base";
import { Skills } from "theoria-native";
import {
	Action,
	Caption,
	Field,
	Header,
	Heading,
} from "~/components/ui/controls";
import { refresh } from "~/stores/desktop";
import { report } from "~/utils/error";
import { t } from "nsh/i18n";
import type { Editor as SkillDraft } from "~/types/skill";

/**
 * Save the whole snapshot so switching tabs or editing Markdown never drops binary files.
 *
 * @example
 * <SkillEditor draft={draft} close={close} />
 */
const SkillEditor = (props: { draft: SkillDraft; close: () => void }) => {
	const { id, document } = props.draft;
	const name = signal("");
	const description = signal("");
	const path = signal("SKILL.md");
	const content = signal(document?.files["SKILL.md"] ?? "");
	const busy = signal(false);
	const title = document ? t("skills.edit") : t("skills.create");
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
							<Tabs
								class="flex-row flex-wrap gap-2"
								accessibilityLabel={t("skills.files")}
							>
								{Object.keys(document.files).map((file) => (
									<Tab
										accessibilityLabel={file}
										selected={path() === file}
										class="justify-center rounded-md border border-border px-3 py-2 text-foreground hover:bg-muted selected:bg-primary selected:text-primary-foreground selected:border-primary"
										onPress={() => {
											document.files[path()] = content();
											path.set(file);
											content.set(document.files[file]);
										}}
									>
										<Text class="text-sm">{file}</Text>
									</Tab>
								))}
							</Tabs>
						) : (
							<View class="gap-3">
								<Caption text={t("skills.name")} />
								<Field
									testID="skill-name"
									value={name()}
									onChange={name.set}
									placeholder={t("skills.name")}
								/>
								<Caption text={t("common.description")} />
								<Input
									testID="skill-description"
									value={description()}
									onChange={(e) => description.set(e.value)}
									multiline
									class="h-24 rounded-md border border-input px-3 py-2 text-sm text-foreground focus:border-primary"
								/>
							</View>
						)}
						<Caption text={t("skills.content")} />
						<Each of={[path()]} key={(file) => file}>
							{(file) => (
								<Editor
									testID="skill-content"
									accessibilityLabel={t("skills.content")}
									language={file()}
									value={content()}
									onChange={({ value }) => content.set(value)}
									softWrap
									class="h-72 rounded-md border border-input bg-background text-foreground focus:border-primary"
								/>
							)}
						</Each>
						<View class="flex-row justify-end gap-2">
							<Action
								label={t("common.cancel")}
								disabled={busy()}
								onPress={props.close}
							/>
							<Action
								label={t("workspace.save")}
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
