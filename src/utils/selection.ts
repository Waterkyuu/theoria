/**
 * Preserve selection order because it determines the execution panel order.
 *
 * @example
 * toggle(["codex"], "claude")
 */
const toggle = <T>(values: T[], item: T) =>
	values.includes(item) ? values.filter((v) => v !== item) : [...values, item];

export { toggle };
