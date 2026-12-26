type Document = {
	/**
	 * Text files keyed by paths relative to the skill root.
	 */
	files: Record<string, string>;
	/**
	 * Includes empty folders that cannot be inferred from the text files.
	 */
	directories: string[];
	/**
	 * Opaque files stay on disk throughout editing.
	 */
	retainedFiles: Record<string, string>;
};

type Editor = {
	/**
	 * Only edits to existing skills have a persistent identifier.
	 */
	id?: string;
	/**
	 * Simple creation collects individual fields instead of a manifest.
	 */
	document?: Document;
};

export type { Document, Editor };
