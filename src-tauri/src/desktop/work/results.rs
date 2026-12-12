//! Side-by-side comparison and selectable transcripts for stored executions.
use super::{composer::glyph, product, tr, Session};
use crate::domain::task::{TaskAgent, TaskDetail, TaskStatus};
use nsh_base::{button, text_view, theme, MarkdownOptions};
use nsh_core::prelude::*;
use nsh_icon::icon;
use nsh_icon_lucide::Lucide;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Metrics {
    /// Wall clock duration reported by the adapter.
    total_duration_ms: Option<u64>,
    /// First output latency when the agent exposes it.
    time_to_first_token_ms: Option<u64>,
    /// Agent usage snapshot, absent on unmetered turns.
    token_usage: Option<Usage>,
    /// Tool count as recorded by the agent.
    tool_call_count: Option<u64>,
    /// Per-tool timings, without sensitive arguments and output.
    tool_calls: Option<Vec<Tool>>,
    /// Changes to the execution directory relative to its task baseline.
    files: Option<Changes>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Usage {
    /// Total input and output tokens.
    total_tokens: u64,
    /// Number of input tokens reported.
    input_tokens: Option<u64>,
    /// Number of generated tokens.
    output_tokens: Option<u64>,
    /// Input tokens read from cache.
    cached_input_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct Changes {
    /// Newly created files.
    added: u64,
    /// Edited files.
    modified: u64,
    /// Deleted files.
    deleted: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tool {
    /// Adapter-reported tool identifier.
    name: String,
    /// Recorded outcome.
    status: String,
    /// Elapsed time for this call.
    duration_ms: u64,
}

fn lifecycle(status: TaskStatus) -> (&'static str, &'static str, u32) {
    match status {
        TaskStatus::Preparing => (
            tr("Preparing", "准备中"),
            tr(
                "Preparing the isolated run directory",
                "正在准备隔离运行目录",
            ),
            0x999999,
        ),
        TaskStatus::Running => (
            tr("Running", "运行中"),
            tr("Generating response…", "正在生成回答…"),
            0x555555,
        ),
        TaskStatus::Waiting => (
            tr("Awaiting user", "等待用户"),
            tr("Waiting for approval", "正在等待批准"),
            0xffbb36,
        ),
        TaskStatus::Completed => (
            tr("Completed", "已完成"),
            tr("Execution record saved", "执行记录已保存"),
            0x23c55e,
        ),
        TaskStatus::Failed => (
            tr("Failed", "失败"),
            tr("Execution failed · inspect logs", "执行失败，请检查日志"),
            0xf04444,
        ),
        TaskStatus::Stopped => (
            tr("Stopped", "已停止"),
            tr("Execution stopped · inspect logs", "执行已停止，请检查日志"),
            0x999999,
        ),
    }
}

fn exchange(
    prompt: &str,
    response: Option<&str>,
    metrics: Option<&Metrics>,
    fallback: &str,
) -> impl IntoElement {
    let label = |title: &'static str| {
        text(title)
            .text_size(px(10.))
            .text_color(|| theme().muted_foreground)
    };
    view()
        .gap_2()
        .child(
            view()
                .p_3()
                .rounded_lg()
                .bg(|| theme().muted)
                .selectable(true)
                .child(label(tr("YOU", "你")))
                .child(text(prompt.to_owned()).text_sm()),
        )
        .children(
            metrics
                .and_then(|m| m.tool_calls.as_ref()?.last())
                .map(|tool| {
                    view()
                        .gap_1()
                        .rounded_lg()
                        .bg(|| theme().muted)
                        .p_3()
                        .child(text(tool.name.clone()).text_xs())
                        .child(
                            text(format!("{}   ·   {} ms", tool.status, tool.duration_ms))
                                .text_xs(),
                        )
                }),
        )
        .child(label(tr("RESPONSE", "回答")))
        .child(
            text_view()
                .markdown(Some(SharedString::from(
                    response.unwrap_or(fallback).to_owned(),
                )))
                .options(MarkdownOptions {
                    images: false,
                    html: false,
                    links: false,
                    ..Default::default()
                })
                .selectable(true)
                .text_sm()
                .line_height(px(20.))
                .text_color(|| theme().foreground),
        )
}

fn metrics(detail: &TaskDetail, agent: &TaskAgent) -> Option<Metrics> {
    detail
        .results
        .iter()
        .find(|r| r.task_agent_id == agent.id)
        .and_then(|r| serde_json::from_str(&r.metrics_json).ok())
}

fn seconds(ms: u64) -> String {
    format!("{:.2} s", ms as f64 / 1000.)
}

fn panel(detail: &TaskDetail, agent: &TaskAgent, session: Session) -> impl IntoElement {
    let (status, activity, color) = lifecycle(agent.status);
    let dot = move || view().size(px(8.)).rounded_full().bg(rgb(color));
    let m = metrics(detail, agent);
    let duration = m
        .as_ref()
        .and_then(|v| v.total_duration_ms)
        .map(seconds)
        .unwrap_or_else(|| "-".into());
    let tokens = m
        .as_ref()
        .and_then(|v| v.token_usage.as_ref())
        .map(|v| v.total_tokens.to_string())
        .unwrap_or_else(|| "-".into());
    let mut body = view().p_4().gap_4().min_h(px(388.));
    let mut turns = detail
        .turns
        .iter()
        .filter(|t| t.task_agent_id == agent.id)
        .peekable();
    if turns.peek().is_none() {
        let answer = detail
            .results
            .iter()
            .find(|r| r.task_agent_id == agent.id)
            .and_then(|r| r.response_text.as_deref());
        body = body.child(exchange(&detail.prompt, answer, m.as_ref(), activity));
    }
    for turn in turns {
        let metrics = serde_json::from_str(&turn.metrics_json).ok();
        body = body.child(exchange(
            &turn.prompt,
            turn.response_text.as_deref(),
            metrics.as_ref(),
            activity,
        ));
    }
    let metadata = format!(
        "{} {}",
        agent
            .model_snapshot
            .as_deref()
            .unwrap_or(product(agent.agent_kind)),
        agent.mode_snapshot.as_deref().unwrap_or("")
    );
    let id = agent.id.clone();
    view()
        .flex_1()
        .min_w(px(0.))
        .rounded_xl()
        .border_1()
        .border_color(|| theme().border)
        .overflow_hidden()
        .child(
            view()
                .h(px(64.))
                .px_4()
                .gap_2()
                .flex_row()
                .items_center()
                .border_b_1()
                .border_color(|| theme().border)
                .child(icon(glyph(agent.agent_kind)).size(px(24.)))
                .child(
                    text(metadata)
                        .text_xs()
                        .text_color(|| theme().muted_foreground)
                        .flex_1(),
                )
                .child(dot())
                .child(text(status).text_xs()),
        )
        .child(
            scroll().h(px(388.)).child(
                body.child(view().flex_1()).child(
                    view()
                        .flex_row()
                        .items_center()
                        .h(px(48.))
                        .rounded_lg()
                        .bg(|| theme().muted)
                        .px_3()
                        .gap_2()
                        .child(dot())
                        .child(text(activity).text_size(px(13.))),
                ),
            ),
        )
        .child(
            view()
                .h(px(48.))
                .px_4()
                .flex_row()
                .items_center()
                .justify_between()
                .bg(|| theme().muted)
                .child(
                    text(format!("{duration} · {tokens} tokens"))
                        .text_xs()
                        .text_color(|| theme().muted_foreground),
                )
                .children(
                    matches!(agent.status, TaskStatus::Running | TaskStatus::Waiting).then(|| {
                        button()
                            .p_2()
                            .accessibility_label(Some(SharedString::from(format!(
                                "{} {}",
                                tr("Stop", "停止"),
                                product(agent.agent_kind)
                            ))))
                            .on_press(move || session.stop(id.clone()))
                            .child(icon(Lucide::Square))
                    }),
                ),
        )
}

pub(super) fn panels(detail: &TaskDetail, session: Session) -> AnyElement {
    let width = window().width.0;
    let columns = match detail.agents.len() {
        3 if width >= 1280. => 3,
        5.. if width >= 1536. => 3,
        2 if width >= 1280. => 2,
        4.. if width >= 1024. => 2,
        _ => 1,
    };
    view()
        .p_6()
        .pb(px(176.))
        .gap_4()
        .children(detail.agents.chunks(columns).map(|row| {
            view()
                .flex_row()
                .gap_4()
                .children(row.iter().map(|agent| panel(detail, agent, session)))
        }))
        .into_element()
}

fn row(label: &str, cells: Vec<Option<String>>) -> AnyElement {
    view()
        .flex_row()
        .items_center()
        .px_3()
        .py_3()
        .border_b_1()
        .border_color(|| theme().border)
        .child(text(label.to_owned()).text_sm().w(px(140.)))
        .children(cells.into_iter().map(|value| {
            text(value.unwrap_or_else(|| tr("Unavailable", "不可用").into()))
                .text_xs()
                .flex_1()
        }))
        .into_element()
}

pub(super) fn summary(
    detail: &TaskDetail,
    show: Signal<bool>,
    full: Signal<bool>,
    expanded: bool,
) -> AnyElement {
    let columns = detail
        .agents
        .iter()
        .map(|a| metrics(detail, a))
        .collect::<Vec<_>>();
    let values = |f: fn(&Metrics) -> Option<String>| {
        columns
            .iter()
            .map(|m| m.as_ref().and_then(f))
            .collect::<Vec<_>>()
    };
    let calls = signal(false);
    let tokens = signal(false);
    let mut lines = Vec::new();
    for index in 0..columns
        .iter()
        .filter_map(|m| Some(m.as_ref()?.tool_calls.as_ref()?.len()))
        .max()
        .unwrap_or(0)
    {
        let cells: Vec<Option<String>> = columns
            .iter()
            .map(|m| {
                let call = m.as_ref()?.tool_calls.as_ref()?.get(index)?;
                Some(format!("{}    {}", call.name, seconds(call.duration_ms)))
            })
            .collect();
        lines.push((format!("{} {}", tr("Call", "调用"), index + 1), cells));
    }
    let table = view()
        .min_w(px(160. + detail.agents.len() as f32 * 190.))
        .p_3()
        .child(
            view().bg(|| theme().muted).rounded_lg().child(row(
                tr("Metric", "指标"),
                detail
                    .agents
                    .iter()
                    .map(|a| Some(product(a.agent_kind).into()))
                    .collect(),
            )),
        )
        .child(row(
            tr("Status", "状态"),
            detail
                .agents
                .iter()
                .map(|a| Some(lifecycle(a.status).0.into()))
                .collect(),
        ))
        .child(row(
            tr("Total duration", "总耗时"),
            values(|m| m.total_duration_ms.map(seconds)),
        ))
        .child(row(
            tr("First token", "首 token"),
            values(|m| m.time_to_first_token_ms.map(seconds)),
        ))
        .child(
            button()
                .on_press(move || tokens.update(|v| *v = !*v))
                .child(row(
                    tr("Total tokens", "总 token"),
                    values(|m| Some(m.token_usage.as_ref()?.total_tokens.to_string())),
                )),
        )
        .child(
            view()
                .pl_2()
                .h(move || px(if tokens.get() { 132. } else { 0. }))
                .overflow_hidden()
                .child(row(
                    tr("Input", "输入"),
                    values(|m| Some(m.token_usage.as_ref()?.input_tokens?.to_string())),
                ))
                .child(row(
                    tr("Output", "输出"),
                    values(|m| Some(m.token_usage.as_ref()?.output_tokens?.to_string())),
                ))
                .child(row(
                    tr("Cached", "缓存"),
                    values(|m| Some(m.token_usage.as_ref()?.cached_input_tokens?.to_string())),
                )),
        )
        .child(
            button()
                .on_press(move || calls.update(|v| *v = !*v))
                .child(row(
                    tr("Tool calls", "工具调用"),
                    values(|m| m.tool_call_count.map(|n| n.to_string())),
                )),
        )
        .child(when(calls, move || {
            view()
                .pl_2()
                .children(lines.iter().map(|(name, cells)| row(name, cells.clone())))
        }))
        .child(row(
            tr("File changes", "文件变化"),
            values(|m| {
                let f = m.files.as_ref()?;
                Some(format!(
                    "{} {} · {} {} · {} {}",
                    tr("Added", "新增"),
                    f.added,
                    tr("Modified", "修改"),
                    f.modified,
                    tr("Deleted", "删除"),
                    f.deleted
                ))
            }),
        ));
    let ratio = signal(0.4f32);
    let origin = stored(0.4f32);
    view()
        .w(move || relative(if expanded { 1. } else { ratio.get() }))
        .min_w(px(360.))
        .border_l_1()
        .border_color(|| theme().border)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .h(px(50.))
                .border_b_1()
                .border_color(|| theme().border)
                .child(
                    view()
                        .flex_1()
                        .child(
                            text(tr("Result summary", "结果汇总"))
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(
                            text(tr("Read-only Task comparison", "只读 Task 级对比"))
                                .text_xs()
                                .text_color(|| theme().muted_foreground),
                        ),
                )
                .child(
                    button()
                        .p_2()
                        .on_press(move || full.update(|v| *v = !*v))
                        .child(icon(if expanded {
                            Lucide::Minimize
                        } else {
                            Lucide::Maximize
                        })),
                )
                .child(
                    button()
                        .p_2()
                        .on_press(move || {
                            show.set(false);
                            full.set(false);
                        })
                        .child(text(tr("Close", "关闭")).text_sm()),
                ),
        )
        .child(scroll().flex_1().child(scroll().horizontal().child(table)))
        .children((!expanded).then(|| {
            view()
                .absolute()
                .left(px(-4.))
                .top(px(0.))
                .bottom(px(0.))
                .w(px(9.))
                .label(tr("Resize result summary", "调整结果汇总宽度"))
                .claim_touches(TouchClaim::on_start())
                .keep_touches(true)
                .on_responder_grant(move |_: &ResponderEvent| {
                    origin.replace(ratio.get_untracked());
                })
                .on_responder_move(move |e: &ResponderEvent| {
                    let width = window().width.0
                        - if crate::desktop::shell::collapsed() {
                            0.
                        } else {
                            287.
                        };
                    ratio.set((origin.get() - e.gesture.delta.x.0 / width).clamp(0.3, 0.7));
                })
        }))
        .into_element()
}
