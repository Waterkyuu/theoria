import { expect, open, test } from "nsh/test";

test("a skill created in TSX reopens from the native library with its manifest", async () => {
	const app = await open("../../App.tsx", {
		host: { params: { temporary: true } },
		platform: "macos",
		width: 1280,
		height: 1000,
	});
	await app.waitFor("text:Skill Library");
	await app.press("text:Skill Library");
	await app.press("text:Add skill");
	await app.press("text:Create in Theoria");
	await app.press("text:Simple creation");
	await app.type("id:skill-name", "Review changes");
	await app.type("id:skill-description", "Check the requested changes");
	await app.type("id:skill-content", "Summarize the diff.");
	await app.press("text:Save");
	await app.waitFor("id:skills-table >> text:Review changes");
	await app.press("text:App settings");
	await app.press("text:Skill Library");
	await app.waitFor("id:skills-table >> text:Review changes");
	await app.press("id:skills-table >> text:Review changes");
	await app.waitFor("id:skill-content");
	expect(app.value("id:skill-content")).toContain("Summarize the diff.");
});

test("returning to a fresh skill library reuses the native list", async () => {
	let reads = 0;
	const app = await open("../../App.tsx", {
		host: { params: { temporary: true } },
		platform: "macos",
		modules: {
			"theoria-native": {
				"Skills.list": () => {
					reads++;
					return [
						{
							id: "review",
							name: "Test review",
							folder: "review",
							description: "Review changes",
							source: "platform",
							mounts: [],
						},
					];
				},
			},
		},
	});
	await app.press("text:Skill Library");
	await app.waitFor("id:skills-table >> text:Test review");
	await app.press("text:App settings");
	await app.waitFor("text:Theme");
	await app.press("text:Skill Library");
	await app.waitFor("id:skills-table >> text:Test review");
	expect(reads).toBe(1);
});
