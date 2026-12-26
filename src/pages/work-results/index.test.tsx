import { expect, open, test } from "nsh/test";

test("a completed task stops polling and reopens from the same history entry", async () => {
	let reads = 0;
	const app = await open("../../App.tsx", {
		host: { params: { temporary: true } },
		platform: "macos",
		width: 1120,
		height: 720,
		clock: {},
		modules: {
			"theoria-native": {
				"Shell.tasks": () => [
					{
						id: "first",
						title: "First task",
						kind: "work",
						workspaceId: null,
						status: "running",
						pinned: false,
					},
				],
				"Work.detail": () => {
					reads++;
					return {
						title: reads === 1 ? "In progress" : "Final result",
						status: reads === 1 ? "running" : "completed",
						agents: [],
					};
				},
			},
		},
	});
	await app.waitFor("text:First task");
	await app.press("text:First task");
	await app.waitFor("text:In progress");
	await app.clock!.runFor(1000);
	await app.waitFor("text:Final result");
	await app.clock!.runFor(2000);
	expect(reads).toBe(2);
	await app.press("text:New Task");
	await app.waitFor("id:task-prompt");
	await app.press("text:First task");
	await app.waitFor("text:Final result");
	expect(reads).toBe(2);
});
