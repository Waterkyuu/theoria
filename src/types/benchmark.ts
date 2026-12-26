import type { Mount } from "./navigation";

import type {
	BenchmarkTag as Tag,
	BenchmarkFile as Asset,
	BenchmarkCheck as Check,
	BenchmarkCase as Case,
	BenchmarkDocument as Document,
	PublicationIssue as Issue,
	DraftView as Draft,
	BenchmarkDraftSummary as DraftSummary,
	CatalogEntry as Summary,
	PublishedBenchmark as Detail,
} from "theoria-native";

type Screen =
	| {
			/** Subpages without a selected entity. */
			name: "catalog" | "drafts" | "import" | "public" | "environment";
	  }
	| {
			/** Edit or create a draft. */
			name: "editor";
			/** Absent for a fresh editor. */
			draft?: Draft;
	  }
	| {
			/** Read a catalog version. */
			name: "overview";
			/** Published content. */
			detail: Detail;
	  }
	| {
			/** Open a workspace version. */
			name: "mounted";
			/** Workspace attachment. */
			mount: Mount;
	  }
	| {
			/** Choose experiment settings. */
			name: "configure";
			/** Content to evaluate. */
			detail: Detail;
			/** Selected attachment. */
			mount: Mount;
	  }
	| {
			/** Attach to a workspace. */
			name: "mount";
			/** Latest catalog version. */
			summary: Summary;
	  };
type Navigate = (screen: Screen) => void;

type PageProps = {
	/** Navigation inside the benchmark library. */
	navigate: Navigate;
};
export type {
	PageProps,
	Asset,
	Case,
	Check,
	Detail,
	Document,
	Draft,
	DraftSummary,
	Issue,
	Navigate,
	Screen,
	Summary,
	Tag,
};
