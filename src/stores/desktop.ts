import { queryClient } from "~/queries/client";
import { type Accessor, batch, context, signal } from "nsh";
import type { Page, Workspace } from "../types/navigation";

const page = signal<Page>({ name: "compose" });
const workspace = signal<string | null>(null);
const Workspaces = context<Accessor<Workspace[]>>(() => []);
const revision = signal(0);
const collapsed = signal(false);
const notice = signal("");
const language = signal("en-US");
const notify = notice.set;

/**
 * Dismiss stale feedback when changing screens.
 *
 * @example
 * go({name:"board"})
 */
const go = (next: Page) =>
	batch(() => {
		notify("");
		page.set(next);
	});

/**
 * Invalidate registered lists after a successful mutation.
 */
const refresh = () => {
	revision.update((n) => n + 1);
	return queryClient.invalidateQueries();
};

/**
 * Refresh the sidebar before displaying a newly created run.
 */
const showRun = (id: string) => {
	refresh();
	go({ name: "benchmark", id });
};

export {
	showRun,
	page,
	workspace,
	Workspaces,
	revision,
	collapsed,
	notice,
	language,
	notify,
	go,
	refresh,
};
