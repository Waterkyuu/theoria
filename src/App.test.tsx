import { expect, open, test } from "nsh/test";

test("settings remain reachable after returning from the skill editor", async () => {
	const app = await open("./App.tsx", {
		host: { params: { temporary: true } },
		platform: "macos",
		width: 1120,
		height: 720,
	});
	await app.waitFor("id:task-prompt");
	await app.press("text:Skill Library");
	await app.waitFor("id:skills-table");
	await app.press("text:Add skill");
	await app.press("text:Create in Theoria");
	await app.press("text:Simple creation");
	await app.waitFor("id:skill-name");
	await app.press("text:Cancel");
	await app.press("text:App settings");
	await app.waitFor("text:Theme");
	expect(app.texts()).toContain("Language");
});
