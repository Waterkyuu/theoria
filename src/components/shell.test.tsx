import { expect, open, test } from "nsh/test";

test("sidebar toggling preserves the composer and navigation returns to personal tasks", async () => {
	const app = await open("../App.tsx", {
		host: { params: { temporary: true } },
		platform: "macos",
		width: 1120,
		height: 720,
	});
	await app.waitFor("id:task-prompt");
	await app.type("id:task-prompt", "Unsent draft");
	await app.press("label:Collapse sidebar");
	await app.waitFor("label:Expand sidebar");
	expect(app.value("id:task-prompt")).toBe("Unsent draft");
	await app.press("label:Expand sidebar");
	await app.press("text:App settings");
	await app.waitFor("text:Theme");
	await app.press("text:New Task");
	await app.waitFor("id:task-prompt");
});

test("creating and removing a managed workspace requires the correct confirmation", async () => {
	const app = await open("../App.tsx", {
		host: { params: { temporary: true } },
		platform: "macos",
		width: 1120,
		height: 720,
	});
	await app.waitFor("label:Add workspace");
	await app.press("label:Add workspace");
	await app.waitFor("id:workspace-name");
	expect(app.enabled("role:button[Create]")).toBe(false);
	await app.type("id:workspace-name", "Shell project");
	await app.press("role:button[Create]");
	await app.waitFor("id:sidebar >> text:Shell project");
	await app.hover("id:sidebar >> text:Shell project");
	await app.press("label:More actions for Shell project");
	await app.press("text:Remove");
	await app.waitFor("id:workspace-name");
	await app.type("id:workspace-name", "Shell");
	expect(app.enabled("role:button[Remove Workspace]")).toBe(false);
	await app.type("id:workspace-name", " project");
	await app.press("role:button[Remove Workspace]");
	await app.waitFor("id:sidebar >> text:Shell project", { state: "gone" });
	await app.waitFor("id:task-prompt");
});

test("run board supports search, filtering, and returning to the editor", async () => {
	const app = await open("../App.tsx", {
		host: { params: { temporary: true } },
		platform: "macos",
		width: 1440,
		height: 900,
	});
	await app.waitFor("text:Run board");
	await app.press("text:Run board");
	await app.waitFor("text:Agent run board");
	await app.press("label:Search tasks");
	await app.type("id:board-query", "theoria-no-match-84276");
	await app.press("role:button[Awaiting user]");
	await app.waitFor("text:No matching tasks");
	await app.press("label:Close");
	await app.press("text:New Task");
	await app.waitFor("id:task-prompt");
});
