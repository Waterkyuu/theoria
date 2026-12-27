import { expect, open, test } from "nsh/test";

test("the task composer keeps the draft when switching agent and permission menus", async () => {
	const app = await open("../../App.tsx", {
		host: { params: { temporary: true } },
		platform: "macos",
		width: 1440,
		height: 900,
	});
	await app.waitFor("id:task-prompt");
	expect(app.enabled("role:button[Send task]")).toBe(false);
	await app.type("id:task-prompt", "Check the output /");
	await app.waitFor("text:Running Agents");
	await app.press("id:task-permissions");
	await app.waitFor("text:Running Agents", { state: "gone" });
	await app.press("role:radio[Read-only files]");
	await app.press("id:task-permissions");
	await app.waitFor("text:Read-only files");
	expect(app.value("id:task-prompt")).toBe("Check the output /");
	expect(app.enabled("role:button[Send task]")).toBe(false);
});
