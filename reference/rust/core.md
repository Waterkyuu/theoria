# Rust core rules

Read this file before changing Rust source under `ext/theoria-native/src/`.

## Architecture

- Keep the entrypoint small. Expose native modules through `src/bridge/` and pass typed values to
  services. Keep NSH element handles, signals, and lifecycle owners on the engine thread.
- Keep business rules in the domain or owning service. Put integration and persistence logic at
  their respective boundaries. Extract shared code when it represents meaningful reuse or isolates
  complex behavior.

## Naming and visibility

- Follow standard Rust naming. Prefer private visibility, then `pub(super)` or `pub(crate)`.
  Reserve `pub` for actual public APIs.
- Use concrete business names. Avoid `resolve` and `normalized` in function and variable names.
  Prefer precise verbs such as `find`, `parse`, `load`, `map`, or `validate`.
- Avoid wildcard imports outside explicit preludes and clearly scoped test modules.

## Ownership and types

- Model valid states with enums, newtypes, and validated constructors.
- Borrow at synchronous boundaries when ownership is unnecessary. Move owned inputs such as
  `String` and `PathBuf` into background jobs.
- Clone only for deliberate snapshots or task boundaries. Use `Arc` for genuine shared ownership.
- Build paths with `Path` and `PathBuf`. Prefer standard conversion traits and derive traits where
  their semantics fit.
- Prefer typed records. Use `serde_json::Value` only for genuinely dynamic external data.
- Avoid `unsafe`. If a platform API requires it, isolate it in `src/platform/`, document every
  safety invariant, and test the safe wrapper.

## Native state and concurrency

- Use view-owned signals for transient state and share state only across the surfaces that need it.
  Scope callbacks to the owning view. Prevent late results from overwriting a newer selection.
- Keep asynchronous service work on Tokio. Use blocking workers for synchronous filesystem scans,
  process probes, and CPU-heavy work. Return results to the engine thread before updating signals.
- Document the owner and synchronization strategy for shared mutable state. Keep synchronous
  critical sections short and release lock guards before awaiting.
- Give each task an owner, an observable failure path, and a shutdown strategy. Distinguish
  closing a view from cancelling the underlying agent execution.
- Bound channels, batches, and buffers. Apply timeouts to external work and retry only transient
  failures, with bounded backoff and jitter.

## Errors

- Preserve error sources in typed results. Map failures to stable, localized messages at the
  presentation boundary. Keep system errors, SQL, paths, prompts, credentials, and stack traces
  out of user-facing errors.
- Avoid `unwrap()` and `expect()` in runtime paths. A startup-only `expect()` must identify the
  failed invariant that prevents startup.
- Handle or propagate errors. Document why an ignored delivery failure is safe when the receiving
  view or worker has already shut down.

## Functions and documentation

- Keep functions focused, prefer pure transformations and early returns, and use enums when a
  boolean parameter would obscure intent.
- Keep short, single-use expressions inline. Explain decisions and invariants in comments.
- Document every named or tuple `struct` field with `///`, including private and test-only fields.
  Add rustdoc to public or reusable APIs and non-obvious contracts.
- Use `if let` for a single relevant pattern, `.iter().enumerate()` when an index is needed, and
  `Self` inside an `impl` unless the concrete type improves clarity.
