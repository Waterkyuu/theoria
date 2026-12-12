//! Native work task composer and execution transcript.
mod results;

mod composer;
use super::{caption, header, notify, refresh, report, request, revision, submit, tr};
use crate::domain::{
    agent_kind::AgentKind,
    task::{TaskDetail, TaskStatus},
};
pub(super) use composer::compose;
use nsh_base::{button, input, theme};
use nsh_core::prelude::*;
use nsh_icon::icon;
use nsh_icon_lucide::Lucide;
use std::time::Duration;

pub(super) const PRODUCTS: [AgentKind; 4] = [
    AgentKind::Codex,
    AgentKind::Claude,
    AgentKind::OpenCode,
    AgentKind::WorkBuddy,
];

pub(super) fn product(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::Codex => "Codex",
        AgentKind::Claude => "Claude Code",
        AgentKind::OpenCode => "OpenCode",
        AgentKind::WorkBuddy => "WorkBuddy",
    }
}

pub(super) fn option(
    label: impl Into<String>,
    selected: impl Fn() -> bool + 'static,
    choose: impl Fn() + 'static,
) -> impl IntoElement {
    let label: String = label.into();
    let selected = computed(selected);
    button()
        .flex_row()
        .items_center()
        .gap_1()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(move || {
            if selected.get() {
                theme().primary
            } else {
                theme().border
            }
        })
        .bg(move || {
            if selected.get() {
                theme().muted
            } else {
                theme().background
            }
        })
        .hover(|s| s.bg(|| theme().muted))
        .on_press(choose)
        .child(when(selected, || icon(Lucide::Check).size(px(13.0))))
        .child(text(label).text_sm())
}

#[derive(Default, Clone, PartialEq)]
struct Launch {
    /// Only the task just created by this surface should start on navigation.
    id: Option<String>,
}

fn task_title(prompt: &str) -> String {
    let first = prompt.trim().lines().next().unwrap_or_default().trim();
    first[..first.floor_char_boundary(120)]
        .chars()
        .take(80)
        .collect()
}

#[derive(Clone, Copy)]
struct Session {
    /// Page lifetime for callbacks that must survive replacing individual cards.
    owner: Owner,
    /// Route identifier, fixed while this page is mounted.
    id: Stored<String>,
    /// Invalidates a previous read as soon as a run or stop finishes.
    version: Signal<u64>,
    /// Whether this view has submitted a turn still in flight.
    pending: Signal<bool>,
    /// Follow-up draft, retained on service errors.
    draft: Signal<String>,
}

impl Session {
    fn run(self, follow_up: Option<Vec<String>>) {
        if self.pending.get_untracked() {
            return;
        }
        let id = self.id.get();
        let prompt = self.draft.get_untracked();
        if follow_up.is_some() && prompt.trim().is_empty() {
            notify(tr("Write a follow-up message first.", "请先输入继续任务的消息").into());
            return;
        }
        self.pending.set(true);
        self.version.update(|v| *v += 1);
        self.owner.run(|| {
            request(
                move |s| async move {
                    let codex = s.codex.clone();
                    let claude = s.claude.clone();
                    match follow_up {
                        Some(selected) => {
                            s.execution
                                .continue_task(&id, &prompt, &selected, codex, claude)
                                .await
                        }
                        None => s.execution.run(&id, codex, claude).await,
                    }
                    .map(|_| ())
                },
                move |result| {
                    self.pending.set(false);
                    match result {
                        Ok(()) => self.draft.set(String::new()),
                        Err(error) => report(error),
                    }
                    refresh();
                },
            )
        });
    }

    fn stop(self, agent: String) {
        self.owner.run(|| {
            submit(
                move |s| async move { s.execution.stop_agent(&agent).await.map(|_| ()) },
                move |()| refresh(),
            )
        });
    }

    fn follow_up(self, detail: &TaskDetail) -> Option<AnyElement> {
        let targets = detail
            .agents
            .iter()
            .filter(|a| {
                a.session_id.is_some()
                    && matches!(a.status, TaskStatus::Completed | TaskStatus::Waiting)
            })
            .collect::<Vec<_>>();
        if targets.is_empty() {
            return None;
        }
        let open = signal(false);
        let chosen = signal(None::<String>);
        let all = tr("All Agents", "全部 Agent");
        let mut menu = composer::popup().w(px(288.)).child(
            button()
                .p_2()
                .on_press(move || {
                    chosen.set(None);
                    open.set(false);
                })
                .child(text(all).text_sm()),
        );
        let labels = targets
            .iter()
            .map(|a| (a.id.clone(), product(a.agent_kind)))
            .collect::<Vec<_>>();
        for target in &targets {
            let id = target.id.clone();
            menu = menu.child(
                button()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .hover(|s| s.bg(|| theme().muted))
                    .on_press(move || {
                        chosen.set(Some(id.clone()));
                        open.set(false);
                    })
                    .child(icon(composer::glyph(target.agent_kind)))
                    .child(text(product(target.agent_kind)).text_sm())
                    .child(caption(
                        target
                            .model_snapshot
                            .clone()
                            .unwrap_or_else(|| tr("Unknown model", "未知模型").into()),
                    )),
            );
        }
        let send = move || self.run(Some(chosen.get_untracked().into_iter().collect()));
        Some(
            view()
                .absolute()
                .bottom(px(24.))
                .left(px(24.))
                .right(px(24.))
                .child(
                    view()
                        .w(relative(1.))
                        .max_w(px(720.))
                        .self_center()
                        .gap_2()
                        .child(
                            menu.opacity(move || if open.get() { 1f32 } else { 0f32 })
                                .h(move || px(if open.get() { 220. } else { 0. }))
                                .overflow_hidden(),
                        )
                        .child(
                            composer::card()
                                .child(
                                    view()
                                        .flex_row()
                                        .p_2()
                                        .border_b_1()
                                        .border_color(|| theme().border)
                                        .child(
                                            button()
                                                .flex_row()
                                                .items_center()
                                                .gap_2()
                                                .h(px(28.))
                                                .px_2()
                                                .on_press(move || open.update(|v| *v = !*v))
                                                .child(
                                                    text(move || {
                                                        chosen.with(|id| {
                                                            labels
                                                                .iter()
                                                                .find(|(key, _)| {
                                                                    Some(key) == id.as_ref()
                                                                })
                                                                .map(|(_, name)| *name)
                                                                .unwrap_or(all)
                                                        })
                                                    })
                                                    .text_xs(),
                                                )
                                                .children(
                                                    targets.iter().take(3).map(|a| {
                                                        icon(composer::glyph(a.agent_kind))
                                                    }),
                                                )
                                                .child(icon(Lucide::ChevronDown).size(px(12.))),
                                        ),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .px_4()
                                        .py_3()
                                        .child(
                                            input()
                                                .value(move || self.draft.get())
                                                .multiline(true)
                                                .submit_behavior(SubmitBehavior::Submit)
                                                .on_change(move |v: &str| {
                                                    self.draft.set(v.to_owned())
                                                })
                                                .on_submit(move |_: &str| send())
                                                .placeholder(tr(
                                                    "Send another message to the existing Agents…",
                                                    "继续向现有 Agent 发送消息…",
                                                ))
                                                .text_sm()
                                                .text_color(|| theme().foreground)
                                                .flex_1()
                                                .h(px(40.)),
                                        )
                                        .child(composer::send(
                                            tr("Send follow-up", "发送继续任务"),
                                            move || {
                                                self.pending.get()
                                                    || self.draft.with(|v| v.trim().is_empty())
                                            },
                                            send,
                                        )),
                                ),
                        ),
                )
                .into_element(),
        )
    }
}

pub(super) fn detail(id: String) -> AnyElement {
    let session = Session {
        owner: Owner::current(),
        id: stored(id.clone()),
        version: signal(0),
        pending: signal(false),
        draft: signal(String::new()),
    };
    let data = signal(None::<TaskDetail>);
    if global::<Launch>().get_untracked().id.as_ref() == Some(&id) {
        global::<Launch>().set(Launch::default());
        session.run(None);
    }
    effect(move || {
        revision().get();
        let version = session.version.get();
        let id = session.id.get();
        submit(
            move |s| async move { s.tasks.get(&id).await },
            move |detail| {
                if version != session.version.get_untracked() {
                    return;
                }
                // A single outstanding read only while this task is active. Service completion
                // invalidates the timer, including when all agents exit before the first tick.
                if detail.task.status == TaskStatus::Running || session.pending.get_untracked() {
                    set_timeout(Duration::from_secs(1), move || {
                        session.version.update(|v| *v += 1)
                    });
                }
                data.set(Some(detail));
            },
        );
    });
    let summary = signal(false);
    let full = signal(false);
    view()
        .flex_1()
        .child(dynamic(move || {
            data.with(|data| {
                let Some(detail) = data else {
                    return caption(tr("Restoring task", "正在恢复任务"));
                };
                let show = summary.get();
                let expanded = show && (full.get() || window().width.0 < 768.);
                let toggle = button()
                    .h(px(28.))
                    .px_2()
                    .border_1()
                    .border_color(|| theme().border)
                    .rounded_md()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .on_press(move || summary.update(|v| *v = !*v))
                    .child(icon(Lucide::Columns3))
                    .child(text(tr("View result summary", "查看结果汇总")).text_xs());
                view()
                    .flex_1()
                    .child(header(
                        detail.task.title.clone(),
                        Some(toggle.into_element()),
                    ))
                    .child(
                        view()
                            .flex_1()
                            .flex_row()
                            .children(
                                (!expanded).then(|| {
                                    scroll().flex_1().child(results::panels(detail, session))
                                }),
                            )
                            .children(
                                show.then(|| results::summary(detail, summary, full, expanded)),
                            ),
                    )
                    .into_element()
            })
        }))
        .child(dynamic(move || {
            if summary.get() && (full.get() || window().width.0 < 768.) {
                return None;
            }
            data.with(|d| d.as_ref().and_then(|d| session.follow_up(d)))
        }))
        .child(composer::floating())
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_title_fits_the_storage_byte_limit_without_splitting_unicode() {
        let prompt = format!("  \n {}\nSecond line", "🦀".repeat(60));
        assert_eq!(task_title(&prompt), "🦀".repeat(30));
        assert_eq!(task_title("   First line  \nOther line"), "First line");
    }
}
