import { language } from "../stores/desktop";

/**
 * Read the active language inside reactive text bindings.
 *
 * @example
 * tr("Save", "保存")
 */
const tr = (en: string, zh: string) => (language().startsWith("zh") ? zh : en);

export { tr };
