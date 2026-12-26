import { notify } from "../stores/desktop";

/**
 * Native failures contain the localized DisplayError message.
 *
 * @example
 * Skills.list().catch(report)
 */
const report = (error: unknown) =>
	notify(error instanceof Error ? error.message : String(error));

export { report };
