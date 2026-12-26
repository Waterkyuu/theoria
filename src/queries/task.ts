import type { QueryObserverOptions } from "@tanstack/query-core";
import { Shell, Work } from "theoria-native";

import type { Task } from "~/types/work";

/**
 * Personal history and each workspace have independent task lists.
 *
 * @example
 * taskList(null)
 */
const taskList = (workspaceId: string | null) => ({
	queryKey: ["tasks", "list", workspaceId],
	queryFn: () => Shell.tasks(workspaceId),
});

/**
 * Poll only while native execution can change a visible transcript.
 *
 * @example
 * taskDetail("task-id")
 */
const taskDetail = (id: string): QueryObserverOptions<Task> => ({
	queryKey: ["tasks", "detail", id],
	queryFn: () => Work.detail(id),
	refetchInterval: ({ state }) =>
		state.status !== "error" &&
		(state.data?.status === "preparing" || state.data?.status === "running")
			? 1000
			: false,
});

export { taskList, taskDetail };
