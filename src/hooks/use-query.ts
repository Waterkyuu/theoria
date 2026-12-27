import { QueryObserver, type QueryObserverOptions } from "@tanstack/query-core";
import { cleanup, effect, signal, untracked } from "nsh";
import { queryClient } from "~/queries/client";
import { report } from "~/utils/error";

/**
 * Let NSH own the subscription while Query Core shares data across screens.
 * Read reactive keys in the effect so switching scopes detaches the old query.
 *
 * @example
 * const library = useQuery(skillLibrary);
 */
const useQuery = <T>(options: () => QueryObserverOptions<T>) => {
	const observer = new QueryObserver(queryClient, untracked(options));
	const result = signal(observer.getCurrentResult());
	cleanup(observer.subscribe(result.set));
	effect(() => observer.setOptions(options()));
	effect(() => {
		const error = result().error;
		if (error) report(error);
	});
	return result;
};

export { useQuery };
