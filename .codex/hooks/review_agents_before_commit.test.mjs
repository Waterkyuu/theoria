import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import {
	mkdtempSync,
	mkdirSync,
	readFileSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, it } from "node:test";

const HOOK_PATH = join(
	dirname(fileURLToPath(import.meta.url)),
	"review_agents_before_commit.mjs",
);
const HOOK_CONFIG_PATH = join(dirname(HOOK_PATH), "..", "hooks.json");

it("configures the hook to run the MJS implementation with Node.js", () => {
	const config = JSON.parse(readFileSync(HOOK_CONFIG_PATH, "utf8"));
	const command = config.hooks.PreToolUse[0].hooks[0].command;

	assert.match(command, /^node .*review_agents_before_commit\.mjs/);
	assert.doesNotMatch(command, /python/i);
});

describe("review_agents_before_commit", () => {
	let repository;

	beforeEach(() => {
		repository = mkdtempSync(join(tmpdir(), "codex-hook-"));
		execFileSync("git", ["init", "--quiet", repository]);
		write("ext/AGENTS.md", "RUST_INSTRUCTIONS");
	});

	afterEach(() => {
		rmSync(repository, { recursive: true, force: true });
	});

	it("loads the Rust review instructions for staged desktop code", () => {
		stage("ext/theoria-native/src/handlers/desktop.rs");
		stage("Cargo.toml");
		const result = runHook("git commit -m 'feat: desktop'");
		const output = result.hookSpecificOutput;
		assert.equal(output.permissionDecision, "deny");
		assert.match(output.additionalContext, /ext\/AGENTS\.md/);
		assert.match(output.additionalContext, /RUST_INSTRUCTIONS/);
	});

	it("leaves non-Rust commits alone", () => {
		stage("ext/AGENTS.md");
		stage(".codex/hooks/example.mjs");

		const completed = invokeHook("git commit -m 'chore: hooks'");
		assert.equal(completed.status, 0);
		assert.equal(completed.stdout, "");
	});

	it("inspects the repository selected by git -C", () => {
		stage("ext/theoria-native/src/lib.rs");
		const targetRepository = mkdtempSync(join(tmpdir(), "codex-hook-target-"));

		try {
			execFileSync("git", ["init", "--quiet", targetRepository]);
			const targetInstructions = join(targetRepository, "ext/AGENTS.md");
			mkdirSync(dirname(targetInstructions), { recursive: true });
			writeFileSync(targetInstructions, "TARGET_GUIDANCE", "utf8");
			const targetFile = join(targetRepository, "ext/lib.rs");
			writeFileSync(targetFile, "change", "utf8");
			execFileSync("git", ["-C", targetRepository, "add", "ext/lib.rs"]);

			const result = runHook(
				`git -C "${targetRepository}" commit -m 'feat: target'`,
			);
			const context = result.hookSpecificOutput.additionalContext;

			assert.match(context, /TARGET_GUIDANCE/);
			assert.doesNotMatch(context, /RUST_INSTRUCTIONS/);
		} finally {
			rmSync(targetRepository, { recursive: true, force: true });
		}
	});

	it("requires the scoped guidance even on a marked retry", () => {
		stage("ext/theoria-native/tests/storage.rs");
		rmSync(join(repository, "ext/AGENTS.md"));
		const result = runHook("CODEX_AGENTS_REVIEWED=1 git commit -m 'test: storage'");
		assert.equal(result.hookSpecificOutput.permissionDecision, "deny");
		assert.match(result.hookSpecificOutput.permissionDecisionReason, /ext\/AGENTS\.md/);
	});

	it("allows a retried commit carrying the review marker", () => {
		stage("ext/lib.rs");

		const completed = invokeHook(
			"CODEX_AGENTS_REVIEWED=1 git commit -m 'feat: desktop'",
		);

		assert.equal(completed.status, 0);
		assert.equal(completed.stdout, "");
	});

	function write(relativePath, content) {
		const path = join(repository, relativePath);
		mkdirSync(dirname(path), { recursive: true });
		writeFileSync(path, content, "utf8");
	}

	function stage(relativePath) {
		write(relativePath, "change");
		execFileSync("git", ["-C", repository, "add", relativePath]);
	}

	function invokeHook(command) {
		return spawnSync("node", [HOOK_PATH], {
			input: JSON.stringify({
				cwd: repository,
				hook_event_name: "PreToolUse",
				tool_input: { command },
				tool_name: "Bash",
			}),
			encoding: "utf8",
		});
	}

	function runHook(command) {
		const completed = invokeHook(command);
		assert.equal(completed.status, 0, completed.stderr);
		assert.notEqual(completed.stdout, "");
		return JSON.parse(completed.stdout);
	}
});
