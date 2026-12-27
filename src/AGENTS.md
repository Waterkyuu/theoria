# Theoria TypeScript guidance

Use TypeScript and TSX for NSH screens, interactions, and frontend state. Import Rust
services from `theoria-native`. NSH generates declarations under `src/.nsh/`. Keep the
NSH theme in `src/theme.json`, shared controls in `src/components/ui/` and shared
types in `src/types/`. Read `DESIGN.md` before changing visual behavior.

## Source layout

```text
src/
├── routers/              # Map navigation state to the active page
├── pages/
│   └── <page>/
│       ├── index.tsx     # Page entry and workflow
│       └── components/   # Components used only by this page
├── components/           # Business components shared across pages
│   └── ui/               # Shared native controls
├── i18n/                 # NSH catalog registration and translation types
│   └── locales/          # One TypeScript catalog per language tag
├── types/                # Shared type declarations
├── constants/            # Shared static data
├── queries/              # Query Core keys, native reads and cache policies
├── stores/               # State shared across screens
├── utils/                # Shared helpers
└── hooks/                # Reactive logic and subscription cleanup
```

Keep types used by only one file beside their owner.

## Commands

Run Bun commands from the repository root. Run `bun install` after dependency changes.

- Start the desktop app with `bun run client-desktop:dev`.
- Format desktop sources and native locale files with `bun run client-desktop:fmt`.
- Run individual checks with `bun run client-desktop:lint`, `bun run client-desktop:fmt:check`
  or `bun run client-desktop:typecheck`.

Before committing frontend changes, run these commands in order and fix any regressions.

1. `bun run client-desktop:check` checks formatting, lint, TypeScript and NSH bindings.
2. `bun run client-desktop:test` runs the headless tests in `src/`.
3. `bun run client-desktop:build` builds the release bundle.

For changes spanning both layers, use `bun run check` and `bun run test` in the first
two steps to include Rust checks and tests. Use `bun run fmt` to format both layers.

## Coding Rules

### Avoid Redundant Type Guards

1. Do not write large numbers of unnecessary type guards that make maintenance difficult. Handle responses strictly according to their declared types.

```tsx
// Bad
type UnknownRecord = Record<string, unknown>;

const isRecord = (value: unknown): value is UnknownRecord => {
	return typeof value === "object" && value !== null && !Array.isArray(value);
};

Array.isArray();

typeof xxx === "string" || typeof xxx === "function";
```

### Do Not Implement Error Handling Separately

1. Use `report()` in `src/utils/error.ts` for native errors. Keep sensitive data out of messages.

### TypeScript

Keep the NSH entry and its test named `App.tsx` and `App.test.tsx`. Keep language tags
in locale filenames such as `en-US.ts` and `zh-CN.ts`. Use lowercase
kebab-case for all other TypeScript and TSX filenames, including tests. For example, use `work-results.tsx`, `benchmark-types.ts` and
`work-results.test.tsx`. Keep component identifiers in PascalCase.

1. Do not use `any` to bypass type checking. If absolutely necessary, use `unknown` and add a comment marking the risk.
2. Types used only by the current file should be declared at module scope, after imports and before the implementation. Types reused across files should be placed in the relevant shared types module.
3. Every field in a type declaration / Zod schema must have a comment explaining its purpose.
4. Use utility types such as `Partial`, `Pick`, and `Omit` appropriately to reduce duplicated type definitions.

### Exports

1. Do not add `export` before every function. Use a consolidated `export` statement at the end instead, such as `export { xxx, xxx }`.

The following examples show the incorrect and preferred approaches:

```tsx
// Bad
export const demo1 = () => {};

export const demo2 = () => {};

// Good
const demo1 = () => {};
const demo2 = () => {};

export { demo1, demo2 };
```

2. Keep type exports separate from value exports, as shown below:

```tsx
export type { xxx, xxx };

export { xxx, xxx };
```

### Imports

Use `~/` for imports across source directories, such as `~/types/work`. Keep
relative imports for siblings and page-local components.

1. Do not add blank lines between imports at the top of a file. The following examples show the incorrect and preferred approaches:

```tsx
// Bad
import { xxx } from "xxx";

import { xxx } from "xxx";

// Good
import { xxx } from "xxx";
import { xxx } from "xxx";
```

### Function Guidelines

1. Prefer arrow functions, such as `() => {}`.
2. Do not prefix function calls with `void`, for example:

```tsx
void helloWorld();
```

3. Do not use generic function names such as `loadData`, `getData`, or `modifySomething`. Name functions according to their business purpose.
4. When more than three `if` branches at the same nesting level compare the same category of state, use a mapping table instead.
5. When an `if` condition combines several business rules, extract the condition into a clearly named predicate function.

```tsx
// Bad
if (user.age >= 18 && user.isActive && user.emailVerified && !user.isBanned) {
	// ...
}

// Good
const canAccess = (user: User) =>
	user.age >= 18 && user.isActive && user.emailVerified && !user.isBanned;

if (canAccess(user)) {
	// ...
}
```

### Styling

Use NSH native Tailwind CSS 4 utilities through `class` and `classList`. Follow
`reference/typescript/tailwindcss.md`. Use semantic tokens, NSH icons and the
existing desktop density. Keep layouts responsive down to the minimum window
size. Check the generated NSH declarations for a built-in component before implementing
custom behavior. Use NSH primitives for missing controls.

### Components

Preserve reactive props by reading them inside bindings. Keep complex branching
and calculations outside JSX. Use signals for mutable interface state and clean
up subscriptions with the owner that created them.

### i18n

1. Use `t` from `nsh/i18n` for user-visible text. Keep matching keys and named placeholders such as `%{name}` in `src/i18n/locales/en-US.ts` and `src/i18n/locales/zh-CN.ts`.
2. Register catalogs through `addTranslations` in `src/i18n/index.ts` before mounting the app. Follow the [NSH i18n guide](../.agents/skills/nsh/references/i18n.md) for type checks and fallback behavior.

### Constants

1. Move constants into `src/constants` when their definitions exceed 30 lines.
2. Name all constants using uppercase letters separated by underscores.

### Testing

1. Place unit test files in the same directory as the files they test. Do not create a separate `_test_` directory. Open `App.tsx` with `host: { params: { temporary: true } }` in `nsh/test` to isolate native data.
2. Tests must follow the red-green-refactor development cycle. Do not write tests afterward based on the existing implementation.
3. Do not use TDD or add tests for minor changes, such as styling updates, additional logging, icon replacements, or comment additions. Implement these changes directly.
4. Do not write tests that inspect or assert `className`, CSS class names, or Tailwind utility classes. Test user-observable behavior instead.

### Comments

1. Every function added or substantially rewritten by AI must include a comment. This requirement includes NSH components, reactive helpers, utility functions, event handlers, and rendering helpers. Page, application, and routing components that accept no props and have no non-obvious constraints are exempt; do not add comments that merely restate their names or rendered content.
2. Comments must explain why the code is written this way, including the intent, constraints, or tradeoffs behind it. Do not merely translate or restate what the code does.
3. Comments must include a usage example. Use JSX for component examples and TypeScript for hook and utility function examples. A usage example is not required when the function has no parameters.
4. Keep examples concise and show the smallest usable invocation. Avoid lengthy business explanations.
5. Never add emojis to comments.
6. When modifying code, do not remove an existing comment without updating the corresponding code. If code that already has comments is modified, update or supplement those comments as needed.
7. Write each type field comment on a single line above the field, including nested fields. Use the form `/** Stable activity identifier. */`.
8. Use multiline JSDoc for function documentation. Leave a blank ` *` line between the description and `@example`. Put `@example` on its own line and its usage example on the following line. Do not put the description on the opening line.

```tsx
/**
 * Probes only when opened so hidden setup dialogs do not start background checks.
 *
 * @example
 * <BenchmarkEnvironmentSetup onChange={invalidatePreview} />
 */
```

### Excessive packaging is strictly prohibited

1. Do not extract a function that is called only once and contains no reusable business logic.

```tsx
// Bad
const getUserName = (user: User) => user.name;

const UserCard = ({ user }: Props) => {
	return <span>{getUserName(user)}</span>;
};

// Good
const UserCard = ({ user }: Props) => {
	return <span>{user.name}</span>;
};
```

2. Do not introduce configuration objects or factory functions for a single fixed implementation.

```tsx
// Bad
const createButtonConfig = () => ({
  color: 'primary',
  variant: 'solid',
});

const config = createButtonConfig();

<Button color={config.color} variant={config.variant} />

// Good
<Button color="primary" variant="solid" />
```

3. Do not create custom hooks for trivial logic used by only one component.

```tsx
// Bad
const useDialogVisible = () => {
	const [visible, setVisible] = useState(false);

	return { visible, setVisible };
};

// Good
const [dialogVisible, setDialogVisible] = useState(false);
```

4. Prefer direct, readable code until abstraction clearly reduces duplication or isolates meaningful business logic.

### Reference documentation

- Read the official NSH skills in `.agents/skills/nsh/` and `.agents/skills/nsh-design-guides/` for the relevant UI or interop task.
- Follow `references/typescript/zod-v4.5.md` if working with Zod schemas.
