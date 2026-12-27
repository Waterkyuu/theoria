import { expect, open, test } from "nsh/test";

test("the results pager requests zero-based trial pages and localizes the run summary", async () => {
	const pages: number[] = [];
	const app = await open("../../App.tsx", {
		host: { params: { temporary: true } },
		platform: "macos",
		locale: "zh-CN",
		width: 1280,
		height: 920,
		modules: {
			"theoria-native": {
				"Shell.tasks": () => [
					{
						id: "run",
						title: "Test run",
						kind: "benchmark",
						workspaceId: null,
						status: "completed",
						pinned: false,
					},
				],
				"Benchmarks.results": (_id: string, page: number) => {
					pages.push(page);
					return {
						id: "run",
						name: "Trial page " + (page + 1),
						status: "completed",
						versionNumber: 1,
						caseCount: 21,
						trialCount: 21,
						fileAccess: "read_only",
						commandExecution: "deny",
						agents: [],
						trials: [],
						completionReason: null,
						cancelRequested: false,
					};
				},
			},
		},
	});
	await app.waitFor("text:Test run");
	await app.press("text:Test run");
	await app.waitFor("text:Trial page 1");
	await app.press("label:下一页");
	await app.waitFor("text:Trial page 2");
	expect(pages).toEqual([0, 1]);
	expect(app.texts()).toContain(
		"v1 · 已完成 · 21 个用例 · 21 次试验 · 只读文件 · 禁止执行命令",
	);
});
