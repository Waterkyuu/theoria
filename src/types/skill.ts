import type { SkillDocument as Document } from "theoria-native";

type Editor = {
	/** Only edits to existing skills have a persistent identifier. */
	id?: string;
	/** Simple creation collects individual fields instead of a manifest. */
	document?: Document;
};

export type { Document, Editor };
