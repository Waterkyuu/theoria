import type { Mount } from "./navigation";

type Tag = {
	/**
	 * Local classification key.
	 */
	id: string;
	/**
	 * User-visible classification.
	 */
	name: string;
	/**
	 * Icon name mapped to the installed Lucide set.
	 */
	icon: string;
};
type Asset = {
	/**
	 * Relative path inside the isolated case workspace.
	 */
	path: string;
	/**
	 * Immutable file identifier in managed storage.
	 */
	assetId: string;
};
type Expected = {
	/**
	 * Expected final answer or complete file content.
	 */
	expected: string;
};
type Check =
	| ({
			/**
			 * Compare the final response.
			 */
			kind: "answer";
	  } & Expected)
	| ({
			/**
			 * Require an output path.
			 */
			kind: "file_exists";
	  } & Pick<Asset, "path">)
	| ({
			/**
			 * Compare text or parsed JSON.
			 */
			kind: "file_text" | "file_json";
	  } & Pick<Asset, "path"> &
			Expected)
	| {
			/**
			 * Execute a private verifier script.
			 */
			kind: "python";
			/**
			 * Stored separately from the agent's starting files.
			 */
			script: Asset;
	  };
type Case = {
	/**
	 * Unique name in the published suite.
	 */
	name: string;
	/**
	 * Full task description.
	 */
	prompt: string;
	/**
	 * Time limit for one independent trial.
	 */
	timeoutMinutes: number;
	/**
	 * Initial public workspace contents.
	 */
	inputFiles: Asset[];
	/**
	 * Every native check must pass.
	 */
	checks: Check[];
};
type Document = {
	/**
	 * Portable template version validated at publication.
	 */
	schemaVersion: 1;
	/**
	 * Catalog name.
	 */
	name: string;
	/**
	 * Summary of the task being measured.
	 */
	description: string;
	/**
	 * Local classification required for publication.
	 */
	tagId: string | null;
	/**
	 * Optional upstream attribution.
	 */
	source: string | null;
	/**
	 * Execution and grading protocol.
	 */
	runner:
		| {
				/**
				 * Built-in local evaluation.
				 */
				kind: "native";
		  }
		| {
				/**
				 * External benchmark execution.
				 */
				kind: "harbor";
				/**
				 * Approved registry dataset.
				 */
				dataset: string;
				/**
				 * Pinned release.
				 */
				version: string;
		  };
	/**
	 * Ordered cases used by run selection.
	 */
	cases: Case[];
};
type Issue = {
	/**
	 * Location of the invalid input in the template.
	 */
	field: string;
	/**
	 * Stable publication rule identifier.
	 */
	code: string;
};
type Draft = {
	/**
	 * Local draft key.
	 */
	id: string;
	/**
	 * Expected revision for the next save.
	 */
	revision: number;
	/**
	 * Definition being edited, absent on new or duplicated suites.
	 */
	benchmarkId: string | null;
	/**
	 * Incomplete working document.
	 */
	document: Document;
	/**
	 * Missing publication requirements.
	 */
	issues: Issue[];
};
type Summary = Pick<Document, "name" | "description"> & {
	/**
	 * Published benchmark key.
	 */
	id: string;
	/**
	 * Selected catalog classification.
	 */
	tagId: string;
	/**
	 * Controls edit versus duplicate.
	 */
	author: string;
	/**
	 * Archived versions remain visible through existing mounts.
	 */
	archived: boolean;
	/**
	 * Latest version offered for mounting.
	 */
	versionId: string;
	/**
	 * Latest published version number.
	 */
	versionNumber: number;
	/**
	 * Cases in the latest version.
	 */
	caseCount: number;
};
type Detail = Pick<Summary, "versionId" | "versionNumber"> & {
	/**
	 * Current catalog information, potentially newer than this attachment.
	 */
	summary: Summary;
	/**
	 * Document for the selected version.
	 */
	document: Document;
};
type Screen =
	| {
			/**
			 * Subpages without a selected entity.
			 */
			name: "catalog" | "drafts" | "import" | "public" | "environment";
	  }
	| {
			/**
			 * Edit or create a draft.
			 */
			name: "editor";
			/**
			 * Absent for a fresh editor.
			 */
			draft?: Draft;
	  }
	| {
			/**
			 * Read a catalog version.
			 */
			name: "overview";
			/**
			 * Published content.
			 */
			detail: Detail;
	  }
	| {
			/**
			 * Open a workspace version.
			 */
			name: "mounted";
			/**
			 * Workspace attachment.
			 */
			mount: Mount;
	  }
	| {
			/**
			 * Choose experiment settings.
			 */
			name: "configure";
			/**
			 * Content to evaluate.
			 */
			detail: Detail;
			/**
			 * Selected attachment.
			 */
			mount: Mount;
	  }
	| {
			/**
			 * Attach to a workspace.
			 */
			name: "mount";
			/**
			 * Latest catalog version.
			 */
			summary: Summary;
	  };
type Navigate = (screen: Screen) => void;

type PageProps = {
	/**
	 * Navigation inside the benchmark library.
	 */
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
	Issue,
	Navigate,
	Screen,
	Summary,
	Tag,
};
