import type { QueryObserverOptions } from "@tanstack/query-core";
import { Shell, Work } from "theoria-native";
import type { TaskSummary } from "~/types/navigation";
import type { Task } from "~/types/work";

/**
 * Personal history and each workspace have independent task lists.
 *
 * @example
 * taskList(null)
 */
const taskList = (workspaceId: string | null) => ({
	queryKey: ["tasks", "list", workspaceId],
	queryFn: async () => (await Shell.tasks(workspaceId)) as TaskSummary[],
});

/**
 * Poll only while native execution can change a visible transcript.
 *
 * @example
 * taskDetail("task-id")
 */
const taskDetail = (id: string): QueryObserverOptions<Task> => ({
	queryKey: ["tasks", "detail", id],
	queryFn: async () => (await Work.detail(id)) as Task,
	refetchInterval: ({ state }) =>
		state.status !== "error" &&
		(state.data?.status === "preparing" || state.data?.status === "running")
			? 1000
			: false,
});

export { taskList, taskDetail };
