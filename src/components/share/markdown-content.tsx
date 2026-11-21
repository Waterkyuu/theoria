import { lazy, Suspense, type ComponentProps } from "react";

const MarkdownRenderer = lazy(() => import("./markdown-renderer"));

/**
 * Keeps the source readable while the first preview loads its parser and math fonts.
 *
 * @example
 * <MarkdownContent>{responseText}</MarkdownContent>
 */
const MarkdownContent = ({
	children,
}: ComponentProps<typeof MarkdownRenderer>) => (
	<Suspense fallback={<div className="whitespace-pre-wrap">{children}</div>}>
		<MarkdownRenderer>{children}</MarkdownRenderer>
	</Suspense>
);

export { MarkdownContent };
