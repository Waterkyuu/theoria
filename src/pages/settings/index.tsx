import {
	batch,
	locale,
	localeSettings,
	Scroll,
	setColorScheme,
	signal,
	Storage,
	Text,
	View,
} from "nsh";
import { Desktop } from "theoria-native";
import { Header, Heading } from "~/components/ui/controls";
import { setLocale, t } from "nsh/i18n";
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
		setLocale(tag);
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
		applyPreference(
			LANGUAGE,
			tag ??
				localeSettings().languages.find((item) =>
					/^(zh|en)(-|$)/i.test(item),
				) ??
				locale(),
		);
	});
};

const Settings = () => {
	const title = () => t("sidebar.settings");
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
							{t("settings.description")}
						</Text>
						<View class="mt-8 rounded-[12px] border border-border bg-card">
							<Preference
								title={t("settings.theme")}
								description={t("settings.themeHelp")}
								options={{
									System: t("settings.system"),
									Light: t("settings.light"),
									Dark: t("settings.dark"),
								}}
								value={mode()}
								select={(value) => save(APPEARANCE, value)}
							/>
							<View class="h-px bg-border" />
							<Preference
								title={t("settings.language")}
								description={t("settings.languageHelp")}
								options={{
									"en-US": t("settings.english"),
									"zh-CN": t("settings.chinese"),
								}}
								value={locale()}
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
