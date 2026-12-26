import { cleanup, computed, effect, signal } from "nsh";
import { Benchmarks } from "theoria-native";
import type { Tag } from "../types/benchmark";
import { report } from "../utils/error";

/**
 * NSH resources discard superseded queries and keep the last result during a refresh.
 */
const useQuery = <T>(request: () => Promise<unknown>) => {
	const result = computed(async () => (await request()) as T);
	effect(() => {
		const error = result.error();
		if (error) report(error);
	});
	return result;
};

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
	const tags = useQuery<Tag[]>(() => Benchmarks.tags());
	const selected = signal(initial);
	const created = (tag: Tag) => {
		tags.mutate([...(tags() ?? []), tag]);
		selected.set(tag.id);
	};
	return { tags, selected, created };
};

export { useTagSelection, useOperation, useQuery };
