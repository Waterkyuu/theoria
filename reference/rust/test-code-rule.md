# Rust Test Code Rules

The purpose of a test is to protect observable behavior, a business rule, or an external contract
that could realistically regress.

## Decide Whether a Test Is Worth Writing

Before adding a test, identify the exact regression it prevents. A test is justified when removing
it could allow at least one of the following to reach users or persisted data unnoticed.

- Incorrect user-visible behavior or an incorrect service result.
- Violation of a domain invariant or business rule.
- Data loss, corruption, incompatible persistence, or a broken migration.
- Incorrect parsing of an external or versioned protocol.
- A security, privacy, permission, path, process, or resource-boundary failure.
- An incorrect state transition, error path, cancellation path, or concurrency outcome.
- Recurrence of a real bug that is not already covered by an existing test.

If none of these risks exists, do not add a test. If existing tests already fail for the relevant
regression, improve or reuse those tests instead of adding another one.

Consider the following questions.

- Could user-observable behavior break?
- Could business logic, data integrity, security, or privacy regress?
- Could a core product flow or external compatibility contract break?

If the answer to all three is no, do not write the test.

## Changes That Require Tests

These changes call for focused tests.

- New business behavior, validation rules, calculations, state transitions, or error handling.
- Bug fixes, with a regression test that fails for the reported defect before the fix.
- Parsers and adapters for external data, including meaningful malformed or partial input.
- Persistence queries, migrations, pagination, ordering, uniqueness, and transaction behavior.
- Native workflows where selection, navigation, or asynchronous updates affect user actions.
- Filesystem and process behavior where platform differences or hostile input matter.
- Concurrency, retry, timeout, cancellation, deduplication, and bounded-resource logic.
- Refactors that expose a previously untested observable risk.

Test the smallest public or module-level behavior that demonstrates the requirement. Cover only
branches with distinct business outcomes.

## Changes That Normally Do Not Need New Tests

The following changes alone rarely warrant tests.

- Renaming, moving, re-exporting, or deduplicating code without changing behavior.
- Formatting, comments, logging text, documentation, imports, or lint-only changes.
- Enum variant existence, derives, type aliases, visibility, or module layout.
- Constants whose values have no independent business rule.
- Trivial getters, setters, constructors that only assign fields, or direct delegation wrappers.
- One arbitrary happy-path constant or enum-to-string mapping.
- Private function call counts, internal collection choice, exact helper boundaries, or other
  implementation details.
- Behavior guaranteed by Rust, Serde, NSH, the standard library, or a dependency itself.
- Compile failures manufactured only to satisfy a red-green-refactor ritual.
- Code already adequately protected by a higher-level repository, service, UI, or contract
  test.

A stable identifier mapping may deserve a test only when it is an external compatibility contract
and is not already exercised at the persistence or external protocol boundary. Test the complete
contract or the relevant round trip in that case.

## Workflow

Use the following workflow for new behavior and bug fixes.

1. Write the smallest test that expresses the missing behavior or regression.
2. Run it and confirm that it fails for the intended reason.
3. Implement the minimum production change.
4. Run the focused test, then the relevant suite.
5. Refactor only while the tests remain green.

For behavior-preserving refactors, run the relevant existing tests before and after the change.
Do not invent a new test merely to create a failing red step. Add a test only if the risk assessment
above reveals an observable behavior that was not already protected.

## Test Design Requirements

- Name the behavior and expected outcome.
- Assert observable outputs, state, persisted records, emitted contracts, or owned side effects.
- Keep each test focused on one meaningful scenario.
- Prefer real domain values and small fixtures. Use a fake only at an actual external boundary.
- Do not add test-only branches or public APIs to production code.
- Avoid snapshots for small typed values. Assert the important contract fields directly.
- Do not assert exact error prose unless the text is a stable user-facing contract. Prefer typed
  error variants or machine-readable codes.
- Make tests deterministic and independent of execution order, wall-clock timing, the network, the
  developer's home directory, or locally installed applications and services.
- Use temporary directories and owned resources for filesystem and process tests.
- A test must fail when its protected behavior is broken. Delete or rewrite tests that cannot catch
  a realistic regression.

## Limit the Number of Tests

Write the minimum set of scenarios needed to protect the behavior. As a default, keep a focused
unit or interaction to no more than three to five core tests.

Add more only when distinct risks remain. Examples include the following.

- Separate business branches with different outcomes.
- A previously reported regression.
- Security, privacy, persistence, or migration behavior.
- A parser compatibility matrix with meaningfully different inputs.
- A state machine, concurrency flow, or asynchronous lifecycle with distinct terminal states.

Do not multiply tests by enum variants, input permutations, or implementation branches when those
cases have the same behavior and risk.

## Rust and NSH test placement

- Put unit tests beside the module in `#[cfg(test)] mod tests`.
- Put black-box crate tests in `tests/` and shared protocol fixtures in `tests/fixtures/`.
  Version fixtures when the upstream format is versioned.
- Run domain and service tests without starting NSH.
- Use `nsh_testing::Headless` with temporary application data for native interaction tests.
  Exercise visible controls and wait for observable changes. Cover relevant state changes such
  as a view closing while a request is in flight.
- Test serialized formats at their owning persistence or external adapter boundary.
- Gate tests by platform only for operating-system-specific behavior. Keep shared contracts portable.
