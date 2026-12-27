import type {
	Mount,
	WorkspaceEntry as Workspace,
	TaskSummary,
} from "theoria-native";

type Page =
	| {
			/** Sidebar destinations that do not need a history selection. */
			name: "compose" | "agents" | "skills" | "board" | "settings";
			/** No task is selected. */
			id?: never;
	  }
	| {
			/** Open the library or a mounted benchmark. */
			name: "benchmarks";
			/** A mount selects a version, not a run. */
			mount?: Mount;
			/** No run is selected. */
			id?: never;
	  }
	| {
			/** History destination selected by the sidebar. */
			name: "work" | "benchmark";
			/** Task or benchmark run identifier. */
			id: string;
	  };

export type { Page, Mount, Workspace, TaskSummary };
