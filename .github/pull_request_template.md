## Summary

Describe the user-visible outcome and the reason for this change.

## Validation

Run the checks in `src/AGENTS.md` and `ext/AGENTS.md` from the repository root.

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --locked --all-targets --all-features -- -D warnings`
- [ ] `cargo test --locked --all-features` with `RUST_TEST_THREADS=2`
- [ ] `cargo check --locked --all-targets --all-features`
- [ ] `bun run check`
- [ ] `bun run test`
- [ ] `bun run build`

## Risk review

- [ ] No new system permission or capability is required
- [ ] Sensitive Agent data is not logged, persisted, or exported unexpectedly
- [ ] macOS, Windows, and Linux behavior has been considered
- [ ] Tests cover new behavior and relevant failure paths

## Screenshots or logs

Include redacted evidence when the change affects UI or runtime behavior.
