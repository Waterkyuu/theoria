import type { Case } from "../types/benchmark";

/**
 * External runners provide their own grading criteria.
 */
const emptyCase = (external: boolean): Case => ({
	name: "",
	prompt: "",
	timeoutMinutes: 10,
	inputFiles: [],
	checks: external ? [] : [{ kind: "answer", expected: "" }],
});

export { emptyCase };
