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
	await app.keyboard.press("alt+shift+down");
	await app.press("text:Save");
	await app.waitFor("id:skills-table >> text:Review changes");
	await app.press("text:App settings");
	await app.press("text:Skill Library");
	await app.waitFor("id:skills-table >> text:Review changes");
	await app.press("id:skills-table >> text:Review changes");
	await app.waitFor("role:tab[SKILL.md]");
	await app.waitFor("id:skill-content");
	expect(app.value("id:skill-content")).toContain(
		"Summarize the diff.\nSummarize the diff.",
	);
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

test("the skill pager exposes the current page and updates the visible rows", async () => {
	const app = await open("../../App.tsx", {
		host: { params: { temporary: true } },
		platform: "macos",
		width: 1280,
		height: 1300,
		modules: {
			"theoria-native": {
				"Skills.list": () =>
					Array.from({ length: 9 }, (_, i) => ({
						id: String(i),
						name: "Skill " + (i + 1),
						folder: String(i),
						description: "Sample",
						source: "platform",
						mounts: [],
					})),
			},
		},
	});
	await app.press("text:Skill Library");
	await app.waitFor("text:Skill 1");
	await app.press("label:Next");
	await app.waitFor("text:Skill 9");
	expect(app.enabled("label:Next")).toBe(false);
	await app.press("label:Previous");
	await app.waitFor("text:Skill 1");
	expect(app.enabled("label:Previous")).toBe(false);
});

for (const operation of ["update", "import"]) {
	test(`a pending Git ${operation} can be cancelled from the skill library`, async () => {
		let finish: () => void;
		const pending = new Promise<void>((done) => {
			finish = done;
		});
		let cancellations = 0;
		const app = await open("../../App.tsx", {
			host: { params: { temporary: true } },
			platform: "macos",
			width: 1280,
			height: 900,
			modules: {
				"theoria-native": {
					"Skills.list": () => [
						{
							id: "local",
							name: "Example",
							description: "Test",
							folder: "example",
							source: "git",
							mounts: [],
						},
					],
					"Skills.updateGit": () => pending,
					"Skills.importGit": () => pending,
					"Skills.cancelGit": () => {
						cancellations++;
						finish();
					},
				},
			},
		});
		await app.waitFor("text:Skill Library");
		await app.press("text:Skill Library");
		if (operation === "update") {
			await app.waitFor("label:Update");
			await app.press("label:Update");
		} else {
			await app.press("text:Add skill");
			await app.press("text:Import from Git");
			await app.type(
				"id:skill-repository",
				"https://example.invalid/fixture.git",
			);
			await app.press("text:Import");
		}
		await app.waitFor("text:Cancel");
		await app.press("text:Cancel");
		await app.waitFor("text:Cancel", { state: "gone" });
		expect(cancellations).toBe(1);
	});
}
