import { expect, open, test } from "nsh/test";

test("language follows the preferred language and switching updates the sidebar and settings", async () => {
	const app = await open("../../App.tsx", {
		host: { params: { temporary: true } },
		platform: "macos",
		locale: "en-US",
		localeSettings: { languages: ["zh-CN", "en-US"] },
	});
	await app.waitFor("text:应用设置");
	await app.press("text:应用设置");
	await app.press("text:简体中文");
	await app.chooseMenuItem("English");
	await app.waitFor("text:Language");
	expect(app.texts()).toContain("New Task");
	await app.press("text:English");
	await app.chooseMenuItem("简体中文");
	await app.waitFor("text:语言");
	expect(app.texts()).toContain("新任务");
});

test("saved language overrides the device language when starting the app", async () => {
	const app = await open("../../App.tsx", {
		host: { params: { temporary: true } },
		platform: "macos",
		locale: "en-US",
		storage: { "theoria.language": "zh-CN" },
	});
	await app.waitFor("text:应用设置");
	expect(app.texts()).toContain("新任务");
});
