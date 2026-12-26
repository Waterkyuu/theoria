import {
	batch,
	locale,
	Scroll,
	setColorScheme,
	signal,
	Storage,
	Text,
	View,
} from "nsh";
import { Desktop } from "theoria-native";
import { Header, Heading } from "../../components/ui/controls";
import { language } from "../../stores/desktop";
import { tr } from "../../utils/i18n";
import { Preference } from "./components/preference";

const APPEARANCE = "theoria.appearance";

const LANGUAGE = "theoria.language";

const mode = signal("System");

/**
 * Keep the original preference keys and match language to supported locales.
 *
 * @example
 * applyPreference(LANGUAGE, "zh-CN")
 */
const applyPreference = (key: string, value: string) => {
	if (key === LANGUAGE) {
		const tag = value.startsWith("zh") ? "zh-CN" : "en-US";
		Desktop.setLocale(tag);
		language.set(tag);
	} else {
		const choice = value === "Dark" || value === "Light" ? value : "System";
		setColorScheme(
			choice === "Dark" ? "dark" : choice === "Light" ? "light" : "system",
		);
		mode.set(choice);
	}
};

/**
 * Apply saved preferences before creating labels and opening the database.
 */
const loadPreferences = async () => {
	const [appearance, tag] = await Promise.all([
		Storage.getItem(APPEARANCE),
		Storage.getItem(LANGUAGE),
	]);
	batch(() => {
		applyPreference(APPEARANCE, appearance ?? "System");
		applyPreference(LANGUAGE, tag ?? locale());
	});
};

const Settings = () => {
	const title = () => tr("App settings", "应用设置");
	const save = async (key: string, value: string) => {
		await Storage.setItem(key, value);
		applyPreference(key, value);
	};
	return (
		<View class="flex-1">
			<Header title={title()} />
			<Scroll class="flex-1">
				<View class="p-6">
					<View class="w-full max-w-[768px] self-center">
						<Heading title={title()} />
						<Text class="mt-2 max-w-[576px] text-[15px] leading-5 text-secondary-foreground">
							{tr(
								"Manage the application's appearance and language preferences. Changes apply immediately.",
								"管理应用的外观与语言偏好，修改会立即生效",
							)}
						</Text>
						<View class="mt-8 rounded-[12px] border border-border bg-card">
							<Preference
								title={tr("Theme", "主题")}
								description={tr(
									"Choose a light or dark appearance, or match your system setting.",
									"选择应用使用浅色、深色或跟随系统外观",
								)}
								options={{
									System: tr("System", "跟随系统"),
									Light: tr("Light", "浅色"),
									Dark: tr("Dark", "深色"),
								}}
								value={mode()}
								select={(value) => save(APPEARANCE, value)}
							/>
							<View class="h-px bg-border" />
							<Preference
								title={tr("Language", "语言")}
								description={tr(
									"Choose the language used throughout the application.",
									"选择应用界面使用的显示语言",
								)}
								options={{ "en-US": "English", "zh-CN": "简体中文" }}
								value={language()}
								select={(value) => save(LANGUAGE, value)}
							/>
						</View>
					</View>
				</View>
			</Scroll>
		</View>
	);
};

export { Settings, loadPreferences };
