# Theoria Rust desktop guidance

## Scope

The desktop imports the Rust extension in `ext/theoria-native/` through Longbridge Native Shell
(NSH). These rules apply to `ext/`. Source paths below are relative to the crate. Run Cargo
commands from the repository root.

Treat local agent metadata, prompts, outputs, arguments, paths, repository names, credentials and
environment data as sensitive.

## Architecture

- Declare Rust modules inline in `src/lib.rs` alongside native module registration and runtime ownership.
  Do not add `mod.rs` files.
- Compose native services in `src/services/desktop.rs` and define NSH APIs in `src/handlers/`.
  Expose typed payloads from `src/dto/` and localized, safe errors from `src/errors/`.
  Keep UI state in the frontend.
- Pass typed inputs from screens to `src/services/`. Put rules and entities in `src/models/domain/`.
  Domain logic and services must remain testable independently of the window system.
- Keep provider formats, settings, command protocols and activity parsers in `src/libs/`.
  Keep native translations in `src/i18n/locales/` and platform-specific helpers in `src/utils/`.
- Use `src/repositories/` for persistence, the other `src/models/` modules for table definitions,
  and `src/db/` for connections and schema migrations. Keep database access off the NSH engine thread.
- Preserve module boundaries without introducing empty layers. Keep developer tooling under
  `.codex/` independent of application builds and runtime dependencies.

## References

Read each applicable reference before editing. Revisit this table when the scope changes.

| Change | Required reference |
| --- | --- |
| Adding and changing rust file | `references/rust/rust.md` |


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
