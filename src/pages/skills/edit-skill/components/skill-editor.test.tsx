import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { SkillEditor } from "./skill-editor";

const { mutateAsync, mutation } = vi.hoisted(() => {
	const mutateAsync = vi.fn();
	return { mutateAsync, mutation: { mutateAsync, isPending: false } };
});
vi.mock("@/queries/skill", () => ({
	useCreatePlatformSkill: () => mutation,
	useSaveSkill: () => mutation,
}));
// Isolate the third-party editing engine; exercise draft management and persistence through its public value contract.
vi.mock("@/components/share/code-editor", () => ({
	CodeEditor: ({
		path,
		value,
		onChange,
	}: {
		path: string;
		value: string;
		onChange: (value: string) => void;
	}) => (
		<textarea
			aria-label={path}
			value={value}
			onChange={(event) => onChange(event.target.value)}
		/>
	),
}));

/**
 * Keep routing real so creation success is observed as returning to the library.
 */
const renderEditor = () =>
	render(
		<MemoryRouter>
			<Routes>
				<Route path="/" element={<SkillEditor />} />
				<Route path="/skills" element={<h1>技能库</h1>} />
			</Routes>
		</MemoryRouter>,
	);

// JSDOM has no layout; place the divider away from the editor and toolbar click targets.
beforeEach(() => {
	vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(
		function (this: HTMLElement) {
			return this.getAttribute("role") === "separator"
				? new DOMRect(700, 0, 1, 800)
				: new DOMRect(0, 0, 1000, 800);
		},
	);
	mutateAsync.mockReset();
	mutation.isPending = false;
});

afterEach(() => vi.restoreAllMocks());

it("starts with frontmatter and saves every file without changing the name", async () => {
	const user = userEvent.setup();
	renderEditor();
	expect(screen.getByRole("textbox", { name: "SKILL.md" })).toHaveValue(
		"---\nname: \ndescription: \n---\n",
	);
	expect(screen.getByRole("button", { name: "保存" })).toBeDisabled();
	await user.clear(screen.getByRole("textbox", { name: "SKILL.md" }));
	const manifest =
		"---\nname: Release_Notes\ndescription: Write notes\n---\n\n# Instructions\n";
	await user.type(screen.getByRole("textbox", { name: "SKILL.md" }), manifest);
	await user.click(screen.getByRole("button", { name: "新建文件" }));
	await user.type(
		screen.getByRole("textbox", { name: "文件路径" }),
		"references/guide.md",
	);
	await user.keyboard("{Enter}");
	await user.type(
		screen.getByRole("textbox", { name: "references/guide.md" }),
		"# Guide",
	);
	await user.click(screen.getByRole("button", { name: "预览" }));
	expect(await screen.findByRole("heading", { name: "Guide" })).toBeVisible();
	await user.click(screen.getByRole("button", { name: "SKILL.md" }));
	expect(screen.getByRole("textbox", { name: "SKILL.md" })).toHaveValue(
		manifest,
	);
	mutateAsync.mockResolvedValue({});
	await user.click(screen.getByRole("button", { name: "保存" }));
	await waitFor(() =>
		expect(screen.getByRole("heading", { name: "技能库" })).toBeVisible(),
	);
	expect(mutateAsync).toHaveBeenCalledWith({
		files: { "SKILL.md": manifest, "references/guide.md": "# Guide" },
	});
});

it("rejects colliding and escaping paths and remembers the directory side", async () => {
	const user = userEvent.setup();
	renderEditor();
	await user.click(screen.getByRole("button", { name: "目录移到左侧" }));
	expect(screen.getByRole("button", { name: "目录移到右侧" })).toBeVisible();
	expect(localStorage.getItem("skill-editor-directory-side")).toBe("left");
	await user.click(screen.getByRole("button", { name: "新建文件" }));
	const path = screen.getByRole("textbox", { name: "文件路径" });
	for (const invalid of [
		"../escape.md",
		"skill.md",
		"SKILL.md/child",
		"CON.txt",
	]) {
		await user.clear(path);
		await user.type(path, invalid);
		await user.keyboard("{Enter}");
		expect(screen.getByRole("alert")).toHaveTextContent("文件路径无效或已存在");
	}
});

it("keeps the draft when saving fails and prevents repeat submission while pending", async () => {
	const user = userEvent.setup();
	const view = renderEditor();
	const manifest = "---\nname: demo\ndescription: Test\n---\n";
	await user.clear(screen.getByRole("textbox", { name: "SKILL.md" }));
	await user.type(screen.getByRole("textbox", { name: "SKILL.md" }), manifest);
	mutateAsync.mockRejectedValue(new Error("save failed"));
	await user.click(screen.getByRole("button", { name: "保存" }));
	expect(await screen.findByRole("alert")).toHaveTextContent("保存失败");
	expect(screen.getByRole("textbox", { name: "SKILL.md" })).toHaveValue(
		manifest,
	);
	mutation.isPending = true;
	view.rerender(
		<MemoryRouter>
			<SkillEditor />
		</MemoryRouter>,
	);
	expect(screen.getByRole("button", { name: "保存中…" })).toBeDisabled();
});

it.each(["", "Creates release notes for users."])(
	"previews metadata as labeled values, including an empty description (%s)",
	async (description) => {
		const user = userEvent.setup();
		renderEditor();
		await user.clear(screen.getByRole("textbox", { name: "SKILL.md" }));
		await user.type(
			screen.getByRole("textbox", { name: "SKILL.md" }),
			`---\n\nname: ddd\ndescription: ${description}\n---\n\n# Instructions`,
		);
		await user.click(screen.getByRole("button", { name: "预览" }));
		const metadata = within(screen.getByRole("region", { name: "元数据" }));
		expect(metadata.getAllByRole("term")[0]).toHaveTextContent("name");
		expect(metadata.getAllByRole("term")[1]).toHaveTextContent("description");
		expect(metadata.getAllByRole("definition")[0]).toHaveTextContent("ddd");
		expect(metadata.getAllByRole("definition")[1].textContent).toBe(
			description,
		);
		expect(metadata.queryByText("---")).not.toBeInTheDocument();
		expect(
			await screen.findByRole("heading", { name: "Instructions" }),
		).toBeVisible();
	},
);

it("creates empty folders and saves files inside them", async () => {
	const user = userEvent.setup();
	renderEditor();
	await user.clear(screen.getByRole("textbox", { name: "SKILL.md" }));
	await user.type(
		screen.getByRole("textbox", { name: "SKILL.md" }),
		"---\nname: demo\ndescription: Test\n---\n",
	);
	await user.click(screen.getByRole("button", { name: "新建文件夹" }));
	await user.type(
		screen.getByRole("textbox", { name: "文件夹路径" }),
		"references",
	);
	await user.keyboard("{Enter}");
	expect(screen.getByText("references")).toBeVisible();
	await user.click(screen.getByRole("button", { name: "新建文件" }));
	await user.type(
		screen.getByRole("textbox", { name: "文件路径" }),
		"guide.md",
	);
	await user.keyboard("{Enter}");
	expect(
		screen.getByRole("textbox", { name: "references/guide.md" }),
	).toBeVisible();
	await user.click(screen.getByRole("button", { name: "选择根目录" }));
	await user.click(screen.getByRole("button", { name: "新建文件夹" }));
	await user.type(
		screen.getByRole("textbox", { name: "文件夹路径" }),
		"scripts",
	);
	await user.keyboard("{Enter}");
	mutateAsync.mockResolvedValue({});
	await user.click(screen.getByRole("button", { name: "保存" }));
	expect(mutateAsync).toHaveBeenCalledWith({
		files: {
			"SKILL.md": "---\nname: demo\ndescription: Test\n---\n",
			"references/guide.md": "",
		},
		directories: ["references", "scripts"],
	});
});

it("renames a folder and keeps the open file contents under its new path", async () => {
	const user = userEvent.setup();
	renderEditor();
	await user.click(screen.getByRole("button", { name: "新建文件" }));
	await user.type(
		screen.getByRole("textbox", { name: "文件路径" }),
		"references/guide.md",
	);
	await user.keyboard("{Enter}");
	await user.type(
		screen.getByRole("textbox", { name: "references/guide.md" }),
		"# Keep this draft",
	);
	await user.click(screen.getByRole("button", { name: "references 的操作" }));
	await user.click(screen.getByRole("menuitem", { name: "重命名" }));
	const path = screen.getByRole("textbox", { name: "文件夹路径" });
	await user.clear(path);
	await user.type(path, "SKILL.md");
	await user.keyboard("{Enter}");
	expect(screen.getByRole("alert")).toBeVisible();
	await user.clear(path);
	await user.type(path, "docs");
	await user.keyboard("{Enter}");
	expect(screen.getByRole("textbox", { name: "docs/guide.md" })).toHaveValue(
		"# Keep this draft",
	);
	expect(screen.queryByText("references")).not.toBeInTheDocument();
});

it("requires confirmation before deleting a folder and allows replacing the manifest", async () => {
	const user = userEvent.setup();
	renderEditor();
	await user.click(screen.getByRole("button", { name: "新建文件" }));
	await user.type(
		screen.getByRole("textbox", { name: "文件路径" }),
		"references/guide.md",
	);
	await user.keyboard("{Enter}");
	await user.click(screen.getByRole("button", { name: "references 的操作" }));
	await user.click(screen.getByRole("menuitem", { name: "删除" }));
	await user.click(
		within(screen.getByRole("alertdialog")).getByRole("button", {
			name: "取消",
		}),
	);
	expect(
		screen.getByRole("textbox", { name: "references/guide.md" }),
	).toBeVisible();
	await user.click(screen.getByRole("button", { name: "references 的操作" }));
	await user.click(screen.getByRole("menuitem", { name: "删除" }));
	await user.click(
		within(screen.getByRole("alertdialog")).getByRole("button", {
			name: "删除",
		}),
	);
	expect(screen.queryByText("references")).not.toBeInTheDocument();
	expect(screen.getByRole("textbox", { name: "SKILL.md" })).toBeVisible();
	await user.click(screen.getByRole("button", { name: "SKILL.md 的操作" }));
	await user.click(screen.getByRole("menuitem", { name: "删除" }));
	await user.click(
		within(screen.getByRole("alertdialog")).getByRole("button", {
			name: "删除",
		}),
	);
	expect(screen.getByRole("button", { name: "保存" })).toBeDisabled();
	expect(screen.getByText("选择或创建文件开始编辑")).toBeVisible();
	await user.click(screen.getByRole("button", { name: "新建文件" }));
	await user.type(
		screen.getByRole("textbox", { name: "文件路径" }),
		"SKILL.md",
	);
	await user.keyboard("{Enter}");
	expect(screen.getByRole("textbox", { name: "SKILL.md" })).toHaveValue("");
});

it("opens actions only from the more button", async () => {
	const user = userEvent.setup();
	renderEditor();
	const file = screen.getByRole("button", { name: "SKILL.md" });
	await user.click(file);
	expect(
		screen.queryByRole("menuitem", { name: "重命名" }),
	).not.toBeInTheDocument();
	await user.pointer({ keys: "[MouseLeft>]", target: file });
	await new Promise((resolve) => setTimeout(resolve, 650));
	expect(
		screen.queryByRole("menuitem", { name: "重命名" }),
	).not.toBeInTheDocument();
	await user.pointer({ keys: "[/MouseLeft]" });
	await user.pointer({ keys: "[MouseRight]", target: file });
	expect(
		screen.queryByRole("menuitem", { name: "重命名" }),
	).not.toBeInTheDocument();
	await user.click(screen.getByRole("button", { name: "SKILL.md 的操作" }));
	expect(screen.getByRole("menuitem", { name: "重命名" })).toBeVisible();
	expect(screen.getByRole("menuitem", { name: "删除" })).toBeVisible();
});

it("creates inline in the selected directory and cancels with Escape", async () => {
	const user = userEvent.setup();
	renderEditor();
	await user.click(screen.getByRole("button", { name: "新建文件夹" }));
	await user.type(
		screen.getByRole("textbox", { name: "文件夹路径" }),
		"references",
	);
	await user.keyboard("{Enter}");
	await user.click(screen.getByRole("button", { name: "SKILL.md" }));
	await user.click(screen.getByText("references"));
	await user.click(screen.getByRole("button", { name: "新建文件夹" }));
	await user.type(
		screen.getByRole("textbox", { name: "文件夹路径" }),
		"examples",
	);
	await user.keyboard("{Enter}");
	await user.click(screen.getByRole("button", { name: "新建文件" }));
	await user.type(
		screen.getByRole("textbox", { name: "文件路径" }),
		"guide.md",
	);
	await user.keyboard("{Enter}");
	expect(
		screen.getByRole("textbox", { name: "references/examples/guide.md" }),
	).toBeVisible();
	await user.click(screen.getByRole("button", { name: "新建文件" }));
	await user.type(
		screen.getByRole("textbox", { name: "文件路径" }),
		"cancelled.md",
	);
	await user.keyboard("{Escape}");
	expect(
		screen.queryByRole("textbox", { name: "文件路径" }),
	).not.toBeInTheDocument();
	expect(screen.queryByText("cancelled.md")).not.toBeInTheDocument();
	await user.click(screen.getByRole("button", { name: "选择根目录" }));
	await user.click(screen.getByRole("button", { name: "新建文件" }));
	await user.type(
		screen.getByRole("textbox", { name: "文件路径" }),
		"README.md",
	);
	await user.keyboard("{Enter}");
	expect(screen.getByRole("textbox", { name: "README.md" })).toBeVisible();
});

it("keeps a resize divider between the document and directory on either side", async () => {
	const user = userEvent.setup();
	renderEditor();
	const directory = screen.getByRole("complementary", { name: "目录" });
	const divider = screen.getByRole("separator", { name: "调整目录宽度" });
	expect(divider).toHaveAttribute("aria-orientation", "vertical");
	const initialSize = divider.getAttribute("aria-valuenow");
	await user.pointer([
		{ target: divider, keys: "[MouseLeft>]", coords: { x: 700, y: 100 } },
		{ target: divider, coords: { x: 600, y: 100 } },
		{ keys: "[/MouseLeft]" },
	]);
	expect(divider.getAttribute("aria-valuenow")).not.toBe(initialSize);
	expect(
		divider.compareDocumentPosition(directory) &
			Node.DOCUMENT_POSITION_FOLLOWING,
	).toBeTruthy();
	await user.click(screen.getByRole("button", { name: "目录移到左侧" }));
	const movedDivider = screen.getByRole("separator", { name: "调整目录宽度" });
	const leftSize = movedDivider.getAttribute("aria-valuenow");
	await user.pointer([
		{ target: movedDivider, keys: "[MouseLeft>]", coords: { x: 700, y: 100 } },
		{ target: movedDivider, coords: { x: 650, y: 100 } },
		{ keys: "[/MouseLeft]" },
	]);
	expect(movedDivider.getAttribute("aria-valuenow")).not.toBe(leftSize);
	expect(
		screen
			.getByRole("complementary", { name: "目录" })
			.compareDocumentPosition(movedDivider) & Node.DOCUMENT_POSITION_FOLLOWING,
	).toBeTruthy();
	expect(screen.getByRole("textbox", { name: "SKILL.md" })).toHaveValue(
		"---\nname: \ndescription: \n---\n",
	);
});

it("opens all existing entries and saves text edits while retaining binary files", async () => {
	const user = userEvent.setup();
	const manifest = "---\nname: demo\ndescription: Existing skill\n---\n";
	render(
		<MemoryRouter>
			<SkillEditor
				skillId="skill-1"
				initialDraft={{
					files: {
						"SKILL.md": manifest,
						"scripts/run.py": "print(1)",
						".hidden": "hidden",
					},
					directories: ["empty", "scripts"],
					retainedFiles: { "image.bin": "image.bin" },
				}}
			/>
		</MemoryRouter>,
	);
	expect(screen.getByRole("textbox", { name: "SKILL.md" })).toHaveValue(
		manifest,
	);
	expect(screen.getByRole("button", { name: ".hidden" })).toBeVisible();
	expect(screen.getByText("empty")).toBeVisible();
	await user.click(screen.getByRole("button", { name: "image.bin" }));
	expect(
		screen.getByText(
			"此文件为非文本文件或超出编辑大小限制，保存时会保留原文件。",
		),
	).toBeVisible();
	expect(
		screen.queryByRole("textbox", { name: "image.bin" }),
	).not.toBeInTheDocument();
	await user.click(screen.getByRole("button", { name: "run.py" }));
	await user.clear(screen.getByRole("textbox", { name: "scripts/run.py" }));
	await user.type(
		screen.getByRole("textbox", { name: "scripts/run.py" }),
		"print(2)",
	);
	await user.click(screen.getByRole("button", { name: "保存" }));
	expect(mutateAsync).toHaveBeenCalledWith({
		files: {
			"SKILL.md": manifest,
			"scripts/run.py": "print(2)",
			".hidden": "hidden",
		},
		directories: ["empty", "scripts"],
		retainedFiles: { "image.bin": "image.bin" },
	});
});

it("renders Markdown tables in preview and preserves their source when switching back", async () => {
	const user = userEvent.setup();
	renderEditor();
	const markdown =
		"---\nname: demo\ndescription: Table preview\n---\n\n| File | Purpose |\n| :--- | ---: |\n| `SKILL.md` | **Instructions** |\n| guide.md | Reference |\n";
	await user.clear(screen.getByRole("textbox", { name: "SKILL.md" }));
	await user.type(screen.getByRole("textbox", { name: "SKILL.md" }), markdown);
	await user.click(screen.getByRole("button", { name: "预览" }));
	const table = await screen.findByRole("table");
	expect(
		within(table).getByRole("columnheader", { name: "File" }),
	).toBeVisible();
	expect(
		within(table).getByRole("cell", { name: "Instructions" }),
	).toBeVisible();
	expect(within(table).getAllByRole("row")).toHaveLength(3);
	await user.click(screen.getByRole("button", { name: "编辑" }));
	expect(screen.getByRole("textbox", { name: "SKILL.md" })).toHaveValue(
		markdown,
	);
});

it("renders inline and block math while preserving the editable Markdown source", async () => {
	const user = userEvent.setup();
	const markdown =
		"---\nname: math-demo\ndescription: Math preview\n---\n\nInline $E=mc^2$.\n\n$$\n\\frac{a}{b}+\\sqrt{x}\n$$\n";
	render(
		<MemoryRouter>
			<SkillEditor
				initialDraft={{
					files: { "SKILL.md": markdown },
					directories: [],
					retainedFiles: {},
				}}
			/>
		</MemoryRouter>,
	);
	await user.click(screen.getByRole("button", { name: "预览" }));
	// JSDOM cannot compute MathML styles; inspect its semantic role without a visibility calculation.
	const formulas = await screen.findAllByRole("math", { hidden: true });
	expect(formulas).toHaveLength(2);
	expect(formulas[1].getAttribute("display")).toBe("block");
	await user.click(screen.getByRole("button", { name: "编辑" }));
	expect(screen.getByRole("textbox", { name: "SKILL.md" })).toHaveValue(
		markdown,
	);
});

it("keeps code literal and leaves the preview usable when a formula is invalid", async () => {
	const user = userEvent.setup();
	const markdown =
		"---\nname: math-demo\ndescription: Math preview\n---\n\n`$literal$`\n\n$\\frac{a}$\n\n# Still readable\n\n$x+1$\n";
	render(
		<MemoryRouter>
			<SkillEditor
				initialDraft={{
					files: { "SKILL.md": markdown },
					directories: [],
					retainedFiles: {},
				}}
			/>
		</MemoryRouter>,
	);
	await user.click(screen.getByRole("button", { name: "预览" }));
	expect(await screen.findByText("$literal$")).toBeVisible();
	expect(screen.getByText("\\frac{a}")).toBeVisible();
	expect(screen.getByRole("heading", { name: "Still readable" })).toBeVisible();
	expect(screen.getAllByRole("math", { hidden: true })).toHaveLength(1);
});
