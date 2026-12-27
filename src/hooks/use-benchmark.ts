import { cleanup, computed, signal } from "nsh";
import { benchmarkTags } from "~/queries/benchmark";
import { queryClient } from "~/queries/client";
import type { Tag } from "~/types/benchmark";
import { report } from "~/utils/error";
import { useQuery } from "./use-query";

/**
 * Prevent duplicate writes and late navigation after the initiating screen closes.
 */
const useOperation = () => {
	const busy = signal(false);
	let current = true;
	cleanup(() => {
		current = false;
	});
	const run = async <T>(
		request: () => Promise<T>,
		done: (value: T) => void,
	) => {
		if (busy() || !current) return;
		busy.set(true);
		try {
			const result = await request();
			if (current) done(result);
		} catch (error) {
			if (current) report(error);
		} finally {
			if (current) busy.set(false);
		}
	};
	return { busy, run };
};

/**
 * Share tag creation and selection within one editor or import screen.
 */
const useTagSelection = (initial: string | null = null) => {
	const result = useQuery(benchmarkTags);
	const tags = computed(() => result().data);
	const selected = signal(initial);
	const created = (tag: Tag) => {
		queryClient.setQueryData<Tag[]>(benchmarkTags().queryKey, (previous) => [
			...(previous ?? []),
			tag,
		]);
		selected.set(tag.id);
	};
	return { tags, selected, created };
};

export { useTagSelection, useOperation };
