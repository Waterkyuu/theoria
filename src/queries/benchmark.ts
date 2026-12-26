import {
	InfiniteQueryObserver,
	type QueryFunctionContext,
	type QueryKey,
} from "@tanstack/query-core";
import { cleanup, effect, signal, untracked } from "nsh";
import { Benchmarks } from "theoria-native";
import type { Detail, DraftSummary, Summary, Tag } from "~/types/benchmark";
import { queryClient } from "./client";

type CatalogFilters = {
	/** Text matched against the catalog. */
	query: string;
	/** Selected tag identifiers. */
	ids: string[];
	/** Author filter, or all authors when omitted. */
	by: string | null;
	/** Server-side sort order. */
	sort: string;
};

/**
 * Reuse the same tag list in the catalog, import form and editor.
 */
const benchmarkTags = () => ({
	queryKey: ["benchmarks", "tags"],
	queryFn: async () => (await Benchmarks.tags()) as Tag[],
});

/**
 * Read the pinned version even when the publication changes.
 *
 * @example
 * benchmarkDetail("benchmark-id", "version-id")
 */
const benchmarkDetail = (id: string, version: string | null) => ({
	queryKey: ["benchmarks", "detail", id, version],
	queryFn: async () => (await Benchmarks.detail(id, version)) as Detail,
});

/**
 * Refresh on every visit because saving an unpublished draft leaves the catalog unchanged.
 *
 * @example
 * benchmarkDrafts(0)
 */
const benchmarkDrafts = (page: number) => ({
	queryKey: ["benchmarks", "drafts", page],
	queryFn: async () => (await Benchmarks.drafts(page)) as DraftSummary[],
	staleTime: 0,
});

/**
 * Keep each filter's loaded pages together when returning from the editor.
 *
 * @example
 * useCatalog(() => ({ query: "", ids: [], by: null, sort: "newest" }))
 */
const useCatalog = (filters: () => CatalogFilters) => {
	const options = () => {
		const { query, ids, by, sort } = filters();
		return {
			queryKey: ["benchmarks", "catalog", query, ids, by, sort],
			initialPageParam: 0,
			queryFn: async ({ pageParam }: QueryFunctionContext<QueryKey, number>) =>
				(await Benchmarks.list(query, ids, by, sort, pageParam)) as Summary[],
			getNextPageParam: (last: Summary[], pages: Summary[][]) =>
				last.length === 30 ? pages.length : undefined,
		};
	};
	const observer = new InfiniteQueryObserver(queryClient, untracked(options));
	const result = signal(observer.getCurrentResult());
	cleanup(observer.subscribe(result.set));
	effect(() => observer.setOptions(options()));
	return result;
};

export { benchmarkTags, benchmarkDetail, benchmarkDrafts, useCatalog };
