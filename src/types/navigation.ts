type Workspace = {
	/**
	 * Persistent registration key.
	 */
	id: string;
	/**
	 * User-facing sidebar label.
	 */
	name: string;
	/**
	 * Ownership determines cleanup behavior.
	 */
	sourceKind: "managed" | "external";
	/**
	 * Registered folder used for display.
	 */
	sourcePath: string;
	/**
	 * Timestamp for pinned registrations.
	 */
	pinnedAtMs: number | null;
};

type Mount = {
	/**
	 * Key of this workspace association.
	 */
	id: string;
	/**
	 * Library entry.
	 */
	benchmarkId: string;
	/**
	 * Published snapshot used for new runs.
	 */
	versionId: string;
	/**
	 * Workspace that owns this association.
	 */
	workspaceId: string;
	/**
	 * Whether the association appears first.
	 */
	pinned: boolean;
};

type Page =
	| {
			/**
			 * Sidebar destinations that do not need a history selection.
			 */
			name: "compose" | "agents" | "skills" | "board" | "settings";
			/**
			 * No task is selected.
			 */
			id?: never;
	  }
	| {
			/**
			 * Open the library or a mounted benchmark.
			 */
			name: "benchmarks";
			/**
			 * A mount selects a version, not a run.
			 */
			mount?: Mount;
			/**
			 * No run is selected.
			 */
			id?: never;
	  }
	| {
			/**
			 * History destination selected by the sidebar.
			 */
			name: "work" | "benchmark";
			/**
			 * Task or benchmark run identifier.
			 */
			id: string;
	  };

export type { Page, Mount, Workspace };
