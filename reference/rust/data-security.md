# Data, platform, and security rules

Read this file when changing filesystem or database access, platform code, permissions, privacy,
exports, or telemetry.

## Filesystem and persistence

- Use the platform application data directory and Theoria's existing application identifier.
  Preserve the database location and workspace layout across upgrades. Report unavailable data
  directories explicitly.
- Treat external paths as untrusted. Restrict access to allowed roots and prevent traversal and
  symlink escape. State the symlink policy at each adapter boundary.
- Use atomic writes and database transactions. Parameterize queries, paginate large result sets,
  and index frequently filtered fields.
- Version schemas and metric rules. Test forward migrations with existing-record fixtures and
  preserve user data.
- Store timestamps in UTC and durations as integer units identified by the field name or type.

## Platform behavior

- Keep platform-specific behavior in `src/platform/` and place `#[cfg(...)]` near implementations.
  Verify relevant differences on macOS, Windows, and Linux.
- Avoid hardcoded path separators, drive letters, home directories, and shell assumptions. Process
  IDs and executable names alone cannot uniquely identify sessions.
- Convert platform observations into common domain types. Represent unavailable metrics explicitly.
- Add platform-specific fixtures for paths, permissions, process output, log rotation, encoding,
  and timestamps when relevant.

## Security and privacy

- Apply least privilege to file access, command execution, and network requests. Honor the
  permissions frozen for each task. Keep changes inside its isolated execution directory.
- Treat agent output and imported documents as untrusted. Rendering content must never grant
  filesystem access, launch commands, or send data over the network without authorization.
- Avoid inspecting credentials, environment values, SSH keys, browser storage, and unrelated
  directories during discovery.
- Persist only the fields required for local functionality. Enforce privacy settings before
  storage. Redact sensitive values before logging, export, and external event delivery. Maintain
  an explicit allowlist of exportable fields.
- Require separate opt-in for telemetry and network transmission. Local collection consent applies
  only to local collection.
