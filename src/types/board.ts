import type { Kind } from "./work";

type Status = "Running" | "Waiting" | "Finished" | "Failed";

type Activity = {
	/**
	 * Opaque local activity identifier.
	 */
	id: string;
	/**
	 * Name provided by the owning agent.
	 */
	title: string | null;
	/**
	 * Agent product key.
	 */
	agent: Kind;
	/**
	 * Column in which the activity belongs.
	 */
	status: Status;
	/**
	 * Last observed update, milliseconds since the Unix epoch.
	 */
	updatedAtMs: number;
	/**
	 * Last reported context usage, if available.
	 */
	usage: {
		/**
		 * Tokens occupied in the latest prompt.
		 */
		used: number;
		/**
		 * Maximum context capacity.
		 */
		window: number;
	} | null;
};

type BoardEvent =
	| Activity[]
	| {
			/**
			 * Sanitized error from the native monitor.
			 */
			error: string;
	  };

export type { Activity, Status, BoardEvent };
