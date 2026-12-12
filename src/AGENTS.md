# Theoria Rust desktop guidance

## Scope

Theoria is a native Rust desktop application built with Longbridge Native Shell (NSH). The root
`Cargo.toml` defines the application. These rules apply to `src/`. Run Cargo commands from the
repository root.

Treat local agent metadata, prompts, outputs, arguments, paths, repository names, credentials and
environment data as sensitive.

## Architecture

- Keep `src/main.rs` limited to startup. Use `src/lib.rs` for module wiring and runtime ownership.
- Keep NSH screens, navigation, user interactions, and service composition in `src/desktop/`.
  Use Rust components and NSH icons. Prefer existing controls and build missing controls from NSH
  primitives. Keep English and Simplified Chinese labels consistent.
- Pass typed inputs from screens to `src/services/`. Put rules and entities in `src/domain/`.
  Domain logic and services must remain testable independently of the window system.
- Keep agent integrations in `src/adapters/` and operating-system differences in `src/platform/`.
- Use `src/repositories/` for persistence, `src/models/` for table definitions, and `src/db/`
  for connections and schema migrations. Keep database access off the NSH engine thread.
- Preserve module boundaries without introducing empty layers. Keep developer tooling under
  `.codex/` independent of application builds and runtime dependencies.

## References

Read each applicable reference before editing. Revisit this table when the scope changes.

| Change | Required reference |
| --- | --- |
| Rust sources, types, module boundaries, NSH state, async work, and errors | `reference/rust/core.md` |
| Agent adapters, process discovery, log decoding, tailing, and child processes | `reference/rust/adapters.md` |
| Filesystem, database, platform behavior, permissions, privacy, and telemetry | `reference/rust/data-security.md` |
| Logging, performance, dependencies, manifests, builds, and configuration | `reference/rust/operations.md` |
| Adding, changing, or deleting tests | `reference/rust/test-code-rule.md` |

## Validation

After changing Rust code, run these commands in order from the repository root.

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
cargo check --all-targets --all-features
```

Run `cargo build --release` after changing manifests, build scripts, platform integration, or
bundling configuration. For visible changes, verify the affected flows in the native app and use
headless NSH tests for repeatable interactions.

Fix regressions and rerun validation. Do not suppress warnings. A narrowly scoped
`#[allow(...)]` requires a comment explaining why the lint is incorrect at that location.

## Definition of done

- Validate untrusted input at the owning boundary and return typed, safe errors.
- Keep UI updates responsive, bound data volumes, and provide cancellation for long-running work.
- Preserve local records and permissions. Document changes to data formats, compatibility,
  migrations, and system access.
- Cover changed behavior and meaningful failure paths with deterministic tests.
- Report validation results and any platform or flow that could not be verified.
