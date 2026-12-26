import { addTranslations } from "nsh/i18n";
import { EN_US } from "./locales/en-US";
import { ZH_CN } from "./locales/zh-CN";

type Placeholders<Text extends string> =
	Text extends `${string}%{${infer Name}}${infer Rest}`
		? Name | Placeholders<Rest>
		: never;

type Messages = {
	[Key in keyof typeof EN_US]: Record<
		Placeholders<(typeof EN_US)[Key]>,
		string | number
	>;
};

declare module "nsh/i18n" {
	// eslint-disable-next-line @typescript-eslint/no-empty-object-type -- NSH exposes an interface for declaration merging.
	interface Translations extends Messages {}
}

// NSH falls back from regional tags to the language and finally to English.
addTranslations({ en: EN_US, "zh-CN": ZH_CN });
