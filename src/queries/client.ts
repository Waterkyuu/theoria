import { environmentManager, QueryClient } from "@tanstack/query-core";

// NSH has timers and a live UI but no browser window. Enable client-side polling.
environmentManager.setIsServer(() => false);

const queryClient = new QueryClient({
	defaultOptions: {
		queries: {
			refetchOnWindowFocus: false,
			retry: false,
			staleTime: 15_000,
		},
	},
});

export { queryClient };
