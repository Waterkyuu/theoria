# Rust Coding Rule

## Architecture

- Keep `main.rs` limited to starting the library entrypoint.
- Keep `lib.rs` as the composition root for state and lifecycle hooks.

## Naming and Visibility

- Follow standard Rust naming and use the narrowest visibility: private, then `pub(crate)`, then
  `pub` only at real crate boundaries.
- Use concrete business names. Do not use `resolve` or `normalized` in function or variable names;
  prefer precise verbs or state names such as `find`, `parse`, `load`, `map`, or `validate`.
- Avoid wildcard imports outside explicit preludes and clearly scoped test modules.
- Put behavior on its owning domain type or service instead of a generic `utils` function.

## Ownership and Types

- Model valid states with enums, newtypes, and validated constructors.
- Borrow at synchronous internal boundaries when ownership is unnecessary.
- Reconsider ownership before cloning. Clone only for deliberate snapshots or task boundaries.
- Use `Path` and `PathBuf`; never construct paths by concatenating separators.
- Prefer standard conversion traits over ad hoc conversion methods.
- Derive useful traits on public types where semantically correct.
- Use explicit DTOs instead of `serde_json::Value`, except at genuinely dynamic adapter boundaries.
- Do not use `unsafe`. If a platform API requires it, isolate it under `platform`, document every
  safety invariant, and test the safe wrapper.

## Functions and Documentation

- Keep functions focused, prefer pure transformations, use early returns, and avoid boolean
  parameters when an enum communicates intent better.
- Do not extract short, single-use operations without reusable meaning.
- Comments explain decisions and invariants, not syntax.
- Every named or tuple `struct` field requires a field-level `///` comment, including private and
  test-only structs. Add rustdoc to public or reusable APIs.

## Readability

- When only one pattern matters, use `if let` instead of `match` with an empty fallback arm.
- When an iteration needs the collection index, use `.iter().enumerate()` instead of an index range
  or manual counter.
- Inside an `impl`, use `Self` in return types, constructors, and struct expressions unless the
  concrete type name is needed for clarity or disambiguation.

## Error Handling

- Use `Option<T>` for expected absence and `Result<T, E>` for operations that can fail.
- Prefer `?` for error propagation.
- Do not use `unwrap()` or `expect()` in normal application logic without a clear justification.
- Never silently discard errors with `let _ = ...`.
- Use explicit error types and preserve the original error sources.
- Never determine the error type by matching error message strings.

## Async and Concurrency

- Keep blocking operations and CPU-intensive work off async executor threads.
- Never hold a synchronous lock across an `.await` point.
- Keep lock scopes as small as possible.
- Define an owner, a shutdown mechanism, and an error handling strategy for each background task.
- Bound the number of tasks, queue sizes, and concurrent requests.

## Dependencies

- Prefer the standard library and existing project dependencies.
- Do not add a third-party dependency for a simple pure function.
- Prefer reusing existing dependency declarations in `[workspace.dependencies]`.
- Avoid enabling unnecessary Cargo features.
- Do not upgrade dependencies unrelated to the current task without explicit approval.

## Compiler and Clippy

- Never use `#[allow(...)]` to hide an issue that should be fixed.
- When `#[allow(...)]` is necessary, apply it at the narrowest scope and explain why.
- Never leave `dbg!()`, `todo!()`, or `unimplemented!()` in production code.
- Follow the project's existing rustfmt and Clippy configuration.
