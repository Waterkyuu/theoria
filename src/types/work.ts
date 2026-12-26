import type { AGENTS } from "../constants/agents";

type Kind = keyof typeof AGENTS;
type Status =
	"preparing" | "running" | "waiting" | "completed" | "failed" | "stopped";

type Probe = {
	/**
	 * Whether the product is installed locally.
	 */
	installed: boolean;
	/**
	 * Whether the user has authenticated with this product.
	 */
	loggedIn: boolean;
	/**
	 * Model from local configuration, when available.
	 */
	model: string | null;
	/**
	 * Local reasoning effort, when available.
	 */
	mode: string | null;
};
type Skill = {
	/**
	 * ID selected for a personal task.
	 */
	id: string;
	/**
	 * Name shown in the mounted or personal skill list.
	 */
	name: string;
	/**
	 * Short explanation from the skill manifest.
	 */
	description: string;
};
type Metrics = {
	/**
	 * Total measured execution time in milliseconds.
	 */
	totalDurationMs: number | null;
	/**
	 * Delay until first output in milliseconds.
	 */
	timeToFirstTokenMs: number | null;
	/**
	 * Token counts are optional across adapters.
	 */
	tokenUsage: {
		/**
		 * Combined usage reported by the provider.
		 */
		totalTokens: number;
		/**
		 * Number of input tokens sent.
		 */
		inputTokens: number | null;
		/**
		 * Number of generated tokens.
		 */
		outputTokens: number | null;
		/**
		 * Input tokens read from the cache.
		 */
		cachedInputTokens: number | null;
	} | null;
	/**
	 * Tool count even when individual calls are absent.
	 */
	toolCallCount: number | null;
	/**
	 * Only public metadata crosses the native boundary.
	 */
	toolCalls:
		| {
				/**
				 * Display name without arguments.
				 */
				name: string;
				/**
				 * Tool execution outcome.
				 */
				status: string;
				/**
				 * Elapsed time in milliseconds.
				 */
				durationMs: number;
		  }[]
		| null;
	/**
	 * Counts relative to the frozen task workspace.
	 */
	files: {
		/**
		 * New files.
		 */
		added: number;
		/**
		 * Edited files.
		 */
		modified: number;
		/**
		 * Removed files.
		 */
		deleted: number;
	} | null;
};
type Agent = Pick<Probe, "model" | "mode"> & {
	/**
	 * Execution identifier used for stop and resume.
	 */
	id: string;
	/**
	 * Product shown on the card.
	 */
	kind: Kind;
	/**
	 * The session may finish before the task.
	 */
	status: Status;
	/**
	 * A private session handle exists in native storage.
	 */
	resumable: boolean;
	/**
	 * Latest result snapshot used for comparison.
	 */
	metrics: Metrics | null;
	/**
	 * Ordered prompts and replies for this agent.
	 */
	turns: {
		/**
		 * User text for the turn.
		 */
		prompt: string;
		/**
		 * Agent output when the turn has finished.
		 */
		response: string | null;
		/**
		 * Tool activity attributed to this turn.
		 */
		metrics: Metrics | null;
	}[];
};
type Task = {
	/**
	 * Saved title from the sidebar.
	 */
	title: string;
	/**
	 * Aggregate status gates follow-up execution.
	 */
	status: Status;
	/**
	 * Sessions in their original panel order.
	 */
	agents: Agent[];
};

export type { Agent, Kind, Probe, Skill, Status, Task };
