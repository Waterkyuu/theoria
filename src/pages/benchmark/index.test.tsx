import { expect, open, test } from "nsh/test";

test("publishing a case makes it available for a workspace evaluation", async () => {
	const app = await open("../../App.tsx", {
		host: { params: { temporary: true } },
		platform: "macos",
		width: 1440,
		height: 1600,
	});
	await app.waitFor("label:Add workspace");
	await app.press("label:Add workspace");
	await app.waitFor("id:workspace-name");
	await app.type("id:workspace-name", "Evaluation");
	await app.press("role:button[Create]");
	await app.waitFor("id:sidebar >> text:Evaluation");
	await app.waitFor("id:task-prompt");
	await app.press("text:Benchmark");
	await app.press("Add new");
	await app.waitFor("New benchmark");
	await app.press("New benchmark");
	await app.type("id:benchmark-name", "Counting");
	await app.type("id:benchmark-description", "Check an answer");
	await app.press("Create tag");
	await app.waitFor("id:tag-name");
	await app.type("id:tag-name", "Arithmetic");
	await app.press("Confirm");
	await app.waitFor("Arithmetic");
	await app.type("id:case-name", "Addition");
	await app.type("id:case-prompt", "What is two plus two?");
	await app.type("id:expected-answer", "4");
	await app.press("Publish");
	await app.waitFor("role:button[Mount]");
	await app.press("role:button[Mount]");
	await app.waitFor("id:mount-targets >> role:button[Evaluation]");
	await app.press("id:mount-targets >> role:button[Evaluation]");
	await app.waitFor("Configure evaluation");
	await app.press("Configure evaluation");
	await app.waitFor("Check and run");
	expect(app.enabled("role:button[Check and run]")).toBe(true);
});

test("the editor shares tags with the catalog and returning reuses its first page", async () => {
	let tags = 0;
	let pages = 0;
	const app = await open("../../App.tsx", {
		host: { params: { temporary: true } },
		platform: "macos",
		width: 1280,
		height: 920,
		modules: {
			"theoria-native": {
				"Benchmarks.tags": () => {
					tags++;
					return [];
				},
				"Benchmarks.list": () => {
					pages++;
					return [];
				},
			},
		},
	});
	await app.press("text:Benchmark");
	await app.waitFor("No benchmarks found. Create one or clear the filters.");
	await app.press("Add new");
	await app.press("New benchmark");
	await app.waitFor("id:benchmark-name");
	await app.press("Back to benchmarks");
	await app.waitFor("No benchmarks found. Create one or clear the filters.");
	expect(tags).toBe(1);
	expect(pages).toBe(1);
});
