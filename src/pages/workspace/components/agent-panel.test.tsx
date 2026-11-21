import "@testing-library/jest-dom/vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { TaskAgent, TaskAgentResult } from "@/types/task";
import { AgentPanel } from "./agent-panel";

const RUNNING_AGENT: TaskAgent = {
	id: "agent-run-1",
	slotIndex: 0,
	agentKind: "codex",
	modelSnapshot: "gpt-5.6-sol",
	modeSnapshot: "high",
	status: "running",
};

const COMPLETE_RESULT: TaskAgentResult = {
	taskAgentId: "agent-run-1",
	finalStatus: "completed",
	responseText: "The workspace review is complete.",
	metrics: {
		totalDurationMs: 134_000,
		tokenUsage: { totalTokens: 18_400 },
		toolCalls: [
			{
				name: "workspace.read",
				arguments: { path: "README.md" },
				result: "file contents",
				status: "completed",
				durationMs: 420,
			},
		],
	},
};

describe("AgentPanel", () => {
	it("labels a missing model snapshot as an unknown model", () => {
		render(
			<AgentPanel
				agent={{
					...RUNNING_AGENT,
					modelSnapshot: null,
					modeSnapshot: null,
				}}
				onStop={vi.fn()}
				prompt="Review the workspace task."
				stopPending={false}
			/>,
		);

		expect(screen.getByText("未知模型")).toBeInTheDocument();
		expect(screen.queryByText("不可用")).not.toBeInTheDocument();
	});

	it("renders the Figma Running state from live Task data and stops one Agent", async () => {
		const user = userEvent.setup();
		const stopAgent = vi.fn();
		render(
			<AgentPanel
				agent={RUNNING_AGENT}
				onStop={stopAgent}
				prompt="Review the workspace task and report the result."
				stopPending={false}
			/>,
		);

		expect(screen.getByText("gpt-5.6-sol high")).toBeInTheDocument();
		expect(
			screen.getByText("Review the workspace task and report the result."),
		).toBeInTheDocument();
		expect(screen.getByText("运行中")).toBeInTheDocument();
		expect(screen.getByText("Agent 正在隔离工作区中执行")).toBeInTheDocument();

		await user.click(screen.getByRole("button", { name: "停止 Codex" }));
		expect(stopAgent).toHaveBeenCalledWith("agent-run-1");
	});

	it("renders the Figma Complete state from persisted response metrics", () => {
		render(
			<AgentPanel
				agent={{ ...RUNNING_AGENT, status: "completed" }}
				onStop={vi.fn()}
				prompt="Review the workspace task and report the result."
				result={COMPLETE_RESULT}
				stopPending={false}
			/>,
		);

		expect(screen.getByText("已完成")).toBeInTheDocument();
		expect(
			screen.getByText("The workspace review is complete."),
		).toBeInTheDocument();
		expect(screen.getByText("workspace.read")).toBeInTheDocument();
		expect(screen.getByText(/README\.md/)).toBeInTheDocument();
		expect(screen.getByText(/file contents/)).toBeInTheDocument();
		expect(screen.getByText("状态: 成功")).toBeInTheDocument();
		expect(screen.getByText("2m 14s · 18.4k tokens")).toBeInTheDocument();
		expect(
			screen.queryByRole("button", { name: "Codex 更多操作" }),
		).not.toBeInTheDocument();
		expect(screen.queryByText("打开记录")).not.toBeInTheDocument();
	});

	it("renders Agent response Markdown as formatted content", async () => {
		render(
			<AgentPanel
				agent={{ ...RUNNING_AGENT, status: "completed" }}
				onStop={vi.fn()}
				prompt="核实最新的官方消息。"
				result={{
					...COMPLETE_RESULT,
					responseText:
						"截至 **2026 年 9 月 2 日**，OpenAI **尚未正式发布 GPT-6.0**。\n\n[OpenAI 官方模型目录](https://developers.openai.com/api/docs/models)",
				}}
				stopPending={false}
			/>,
		);

		expect(
			await screen.findByText("尚未正式发布 GPT-6.0", { selector: "strong" }),
		).toBeInTheDocument();
		expect(
			screen.getByRole("link", { name: "OpenAI 官方模型目录" }),
		).toHaveAttribute("href", "https://developers.openai.com/api/docs/models");
	});

	it("keeps the existing Stop control available while an Agent is waiting", async () => {
		const user = userEvent.setup();
		const stopAgent = vi.fn();
		render(
			<AgentPanel
				agent={{ ...RUNNING_AGENT, status: "waiting" }}
				onStop={stopAgent}
				prompt="Choose a test suite."
				stopPending={false}
			/>,
		);

		await user.click(screen.getByRole("button", { name: "停止 Codex" }));
		expect(stopAgent).toHaveBeenCalledWith("agent-run-1");
	});

	it("maps failed and stopped executions to the Figma Error treatment", () => {
		render(
			<AgentPanel
				agent={{ ...RUNNING_AGENT, status: "failed" }}
				onStop={vi.fn()}
				prompt="Review the workspace task."
				result={{
					...COMPLETE_RESULT,
					finalStatus: "failed",
					responseText: "Execution failed.",
				}}
				stopPending={false}
			/>,
		);

		expect(screen.getByText("失败")).toBeInTheDocument();
		expect(screen.getByText("执行失败，请检查日志")).toBeInTheDocument();
	});
});

it("renders tables and math in Agent responses using the shared Markdown configuration", async () => {
	render(
		<AgentPanel
			agent={{ ...RUNNING_AGENT, status: "completed" }}
			onStop={vi.fn()}
			prompt="Show the result"
			stopPending={false}
			result={{
				...COMPLETE_RESULT,
				responseText:
					"| Formula | Result |\n| --- | --- |\n| $x^2$ | 4 |\n\n$$\n\\frac{1}{2}\n$$",
			}}
		/>,
	);
	expect(await screen.findByRole("table")).toBeVisible();
	expect(screen.getByRole("columnheader", { name: "Formula" })).toBeVisible();
	// MathML is readable by assistive technology, but JSDOM does not implement its computed styles.
	expect(screen.getAllByRole("math", { hidden: true })).toHaveLength(2);
});
