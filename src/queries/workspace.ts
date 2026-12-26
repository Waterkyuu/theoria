import type { QueryFunctionContext } from "@tanstack/query-core";
import { Shell, type NamedMount } from "theoria-native";

/**
 * The sidebar and workspace pickers share a single registry.
 */
const workspaces = () => ({
	queryKey: ["workspaces", "list"],
	queryFn: () => Shell.workspaces(),
});

/**
 * Stop requesting pages when the workspace tree closes.
 *
 * @example
 * workspaceMounts("workspace-id")
 */
const workspaceMounts = (id: string) => ({
	queryKey: ["workspaces", id, "mounts"],
	queryFn: async ({ signal }: QueryFunctionContext) => {
		const rows: NamedMount[] = [];
		for (let page = 0; !signal.aborted; page++) {
			const chunk = await Shell.mounts(id, page);
			rows.push(...chunk);
			if (chunk.length < 30) break;
		}
		return rows;
	},
});

export { workspaces, workspaceMounts };
