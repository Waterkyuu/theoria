//! Bottom-anchored task composer and its native popovers.
use super::{product, task_title, Launch, PRODUCTS};
use crate::{
    adapters::process::{AgentProcessStates, SystemAgentProcessAdapter},
    desktop::{
        header, page, refresh, report, request, services::inspect_agent, submit, tr, workspace,
        Page,
    },
    domain::{
        agent_kind::AgentKind, agent_status::AgentInitStatus, skill::Skill, workspace::Workspace,
    },
    error::AppError,
    services::{
        process::check_agent_processes,
        task::{CreateTaskAgentInput, CreateTaskInput},
    },
};
use nsh_base::{button, input, theme};
use nsh_core::{element::View, prelude::*};
use nsh_icon::{icon, Icon};
use nsh_icon_lucide::Lucide;

const LINE: AdaptiveColor = AdaptiveColor {
    light: rgb(0xd4d4d4).to_hsla(),
    dark: rgb(0x484848).to_hsla(),
};
const MUTED: AdaptiveColor = AdaptiveColor {
    light: rgb(0xa3a3a3).to_hsla(),
    dark: rgb(0x8f8f8f).to_hsla(),
};

#[derive(Clone, Copy, PartialEq)]
enum Menu {
    Closed,
    Agents,
    Skills,
    Permissions,
    Environment,
}

#[derive(Clone, Copy)]
struct Composer {
    /// Only one popover may be open at once.
    menu: Signal<Menu>,
    /// Input text, including a possible trailing slash.
    prompt: Signal<String>,
    /// Selected local products in execution order.
    agents: Signal<Vec<AgentKind>>,
    /// Local status for each supported product.
    status: [Signal<Option<Result<AgentInitStatus, AppError>>>; 4],
    /// Current running process flags.
    processes: Signal<AgentProcessStates>,
    /// Workspace mounts or library entries.
    skills: Signal<Vec<Skill>>,
    /// Personal skill choices, always empty for mounted workspaces.
    selected: Signal<Vec<String>>,
    /// Access to isolated files.
    files: Signal<&'static str>,
    /// Agent command policy.
    commands: Signal<&'static str>,
    /// Task preparation in progress.
    busy: Signal<bool>,
}

pub(super) fn glyph(kind: AgentKind) -> Icon {
    match kind {
        AgentKind::Codex => Lucide::SquareTerminal,
        AgentKind::Claude => Lucide::Asterisk,
        AgentKind::OpenCode => Lucide::Code,
        AgentKind::WorkBuddy => Lucide::Bot,
    }
}

fn toggle<T: PartialEq>(list: &mut Vec<T>, item: T) {
    if list.contains(&item) {
        list.retain(|v| v != &item);
    } else {
        list.push(item);
    }
}

pub(super) fn card() -> View {
    view()
        .rounded(px(16.))
        .border_1()
        .border_color(LINE)
        .bg(|| theme().card)
        .shadow_md()
}

pub(super) fn popup() -> View {
    view()
        .rounded_lg()
        .bg(|| theme().background)
        .border_1()
        .border_color(|| theme().border)
        .shadow_lg()
        .p_2()
        .gap_1()
}

pub(super) fn send(
    label: &'static str,
    disabled: impl Fn() -> bool + 'static,
    send: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .accessibility_label(Some(SharedString::from(label)))
        .size(px(32.))
        .rounded_full()
        .items_center()
        .justify_center()
        .bg(|| theme().primary)
        .disabled(disabled)
        .disabled_style(|s| s.bg(LINE))
        .on_press(send)
        .child(icon(Lucide::ArrowUp).text_color(|| theme().primary_foreground))
}

fn permissions<const N: usize>(
    title: &'static str,
    current: Signal<&'static str>,
    options: [(&'static str, &'static str); N],
) -> View {
    view()
        .gap_1()
        .child(
            text(title.to_uppercase())
                .text_size(px(11.))
                .text_color(|| theme().muted_foreground)
                .px_3()
                .pt_1(),
        )
        .children(options.map(|(label, value)| {
            button()
                .flex_row()
                .items_center()
                .px_3()
                .py_2()
                .rounded_md()
                .hover(|s| s.bg(|| theme().muted))
                .on_press(move || current.set(value))
                .child(text(label).text_sm().flex_1())
                .child(when(
                    move || current.get() == value,
                    || icon(Lucide::CircleCheck),
                ))
        }))
}

impl Composer {
    fn new() -> Self {
        let state = Self {
            menu: signal(Menu::Closed),
            prompt: signal(String::new()),
            agents: signal(Vec::new()),
            status: PRODUCTS.map(|_| signal(None)),
            processes: signal(AgentProcessStates::default()),
            skills: signal(Vec::new()),
            selected: signal(Vec::new()),
            files: signal("allow_edits"),
            commands: signal("allow"),
            busy: signal(false),
        };
        let owner = Owner::current();
        let requested = stored(false);
        effect(move || {
            if !matches!(state.menu.get(), Menu::Agents | Menu::Environment) {
                return;
            }
            // Only enumerate processes while the corresponding picker is visible.
            submit(
                |_| async {
                    tokio::task::spawn_blocking(|| {
                        check_agent_processes(&mut SystemAgentProcessAdapter::default())
                    })
                    .await
                    .map_err(|_| AppError::WorkerFailed)?
                },
                move |snapshot| state.processes.set(snapshot),
            );
            // Keep the initial configuration probes alive when a quick selection closes the menu.
            if !requested.replace(true) {
                owner.run(|| {
                    for (kind, status) in PRODUCTS.into_iter().zip(state.status) {
                        request(
                            move |s| inspect_agent(s, kind),
                            move |value| status.set(Some(value)),
                        );
                    }
                });
            }
        });
        state
    }

    fn toggle(self, menu: Menu) {
        self.menu
            .update(|active| *active = if *active == menu { Menu::Closed } else { menu });
    }

    fn environment(self, picker: bool) -> View {
        let states = self.processes.get();
        let running = [
            states.codex,
            states.claude,
            states.opencode,
            states.workbuddy,
        ];
        let count = running.iter().filter(|v| **v).count();
        let mut body = popup().child(
            view()
                .flex_row()
                .items_center()
                .px_2()
                .py_2()
                .justify_between()
                .child(
                    text(if picker {
                        tr("Running Agents", "已启动的 Agent")
                    } else {
                        tr("Agent environment", "Agent 环境")
                    })
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM),
                )
                .child(
                    text(if picker {
                        "/agent".to_owned()
                    } else {
                        format!("{} {}", count, tr("running", "个已启动"))
                    })
                    .text_xs()
                    .text_color(|| theme().muted_foreground),
                ),
        );
        for ((kind, status), running) in PRODUCTS.into_iter().zip(self.status).zip(running) {
            if picker && !running {
                continue;
            }
            let (description, installation) = match status.get() {
                Some(Ok(s)) => {
                    let summary = [s.config.model, s.config.reasoning_effort]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" · ");
                    let installed = if !s.login.installed {
                        tr("Not installed", "未安装")
                    } else if !s.login.logged_in {
                        tr("Not signed in", "未登录")
                    } else {
                        tr("Installed", "已安装")
                    };
                    (
                        if summary.is_empty() {
                            tr("Unavailable", "不可用").to_owned()
                        } else {
                            summary
                        },
                        installed,
                    )
                }
                Some(Err(_)) => (tr("Login check failed", "登录检查失败").into(), "—"),
                None => (tr("Checking…", "检查中…").into(), "—"),
            };
            let row = view()
                .flex_row()
                .gap_3()
                .items_center()
                .p_2()
                .child(
                    view()
                        .size(px(32.))
                        .items_center()
                        .justify_center()
                        .border_1()
                        .border_color(|| theme().border)
                        .rounded_md()
                        .child(icon(glyph(kind))),
                )
                .child(
                    view()
                        .flex_1()
                        .gap_1()
                        .child(
                            text(product(kind))
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM),
                        )
                        .child(
                            text(description)
                                .text_xs()
                                .text_color(|| theme().muted_foreground),
                        ),
                )
                .child(
                    view()
                        .items_end()
                        .gap_1()
                        .child(
                            view()
                                .flex_row()
                                .gap_1()
                                .items_center()
                                .child(view().size(px(6.)).rounded_full().bg(move || {
                                    if running {
                                        rgb(0x27c93f).into()
                                    } else {
                                        theme().muted_foreground
                                    }
                                }))
                                .child(
                                    text(if running {
                                        tr("Running", "已启动")
                                    } else {
                                        tr("Not started", "未启动")
                                    })
                                    .text_xs(),
                                ),
                        )
                        .children((!picker).then(|| {
                            text(installation)
                                .text_size(px(11.))
                                .text_color(|| theme().muted_foreground)
                        })),
                )
                .child(when(
                    move || picker && self.agents.with(|agents| agents.contains(&kind)),
                    || icon(Lucide::CircleCheck),
                ));
            if picker {
                body = body.child(
                    button()
                        .rounded_md()
                        .hover(|s| s.bg(|| theme().muted))
                        .on_press(move || {
                            self.agents.update(|agents| toggle(agents, kind));
                            self.prompt.update(|prompt| {
                                if let Some(clean) = prompt.trim_end().strip_suffix('/') {
                                    *prompt = clean.to_owned();
                                }
                            });
                            self.menu.set(Menu::Closed);
                        })
                        .child(row),
                );
            } else {
                body = body.child(row);
            }
        }
        if !picker {
            body = body.child(
                text(tr(
                    "Installation, process, and current configuration for local Agents",
                    "本机 Agent 的安装、启动和当前配置",
                ))
                .text_xs()
                .p_2()
                .text_color(|| theme().muted_foreground),
            );
        }
        body
    }

    fn skills(self, locked: bool) -> View {
        let items = self.skills.get();
        if items.is_empty() {
            return popup().child(
                text(tr("No skills are available", "暂无可用技能"))
                    .text_xs()
                    .p_2(),
            );
        }
        popup().child(scroll().h(px((items.len().min(4) * 64) as f32)).children(
            items.into_iter().map(|skill| {
                let key = skill.id.clone();
                button()
                    .flex_row()
                    .gap_2()
                    .items_center()
                    .h(px(64.))
                    .px_3()
                    .rounded_md()
                    .hover(|s| s.bg(|| theme().muted))
                    .disabled(locked)
                    .on_press(move || self.selected.update(|ids| toggle(ids, skill.id.clone())))
                    .child(icon(Lucide::Puzzle))
                    .child(
                        view()
                            .flex_1()
                            .gap_1()
                            .child(text(skill.display_name).text_sm())
                            .child(
                                text(skill.description)
                                    .text_xs()
                                    .text_color(|| theme().muted_foreground),
                            ),
                    )
                    .child(when(
                        move || locked || self.selected.with(|ids| ids.contains(&key)),
                        || icon(Lucide::CircleCheck),
                    ))
            }),
        ))
    }

    fn submit(self) {
        let prompt = self.prompt.get_untracked().trim().to_owned();
        if self.busy.get_untracked()
            || prompt.is_empty()
            || self.agents.with_untracked(Vec::is_empty)
        {
            return;
        }
        let agents = self
            .agents
            .get_untracked()
            .into_iter()
            .map(|agent_kind| {
                let config = PRODUCTS
                    .into_iter()
                    .zip(self.status)
                    .find(|(kind, _)| *kind == agent_kind)
                    .and_then(|(_, status)| status.get_untracked()?.ok())
                    .map(|s| s.config);
                CreateTaskAgentInput {
                    agent_kind,
                    model: config.as_ref().and_then(|v| v.model.clone()),
                    mode: config.and_then(|v| v.reasoning_effort),
                }
            })
            .collect();
        let input = CreateTaskInput {
            workspace_id: workspace().get_untracked(),
            title: task_title(&prompt),
            prompt,
            agents,
            file_access: self.files.get_untracked().into(),
            command_execution: self.commands.get_untracked().into(),
            skill_ids: self.selected.get_untracked(),
        };
        self.busy.set(true);
        request(
            move |s| async move { s.tasks.create(input).await },
            move |result| {
                self.busy.set(false);
                match result {
                    Ok(detail) => {
                        global::<Launch>().set(Launch {
                            id: Some(detail.task.id.clone()),
                        });
                        refresh();
                        page().set(Page::Work(detail.task.id));
                    }
                    Err(error) => report(error),
                }
            },
        );
    }
    fn toolbar(self, locked: bool) -> View {
        let count = move || {
            if locked {
                self.skills.with(Vec::len)
            } else {
                self.selected.with(Vec::len)
            }
        };
        view()
            .flex_row()
            .items_center()
            .gap_1()
            .border_t_1()
            .border_color(|| theme().border)
            .p_2()
            .text_size(px(12.))
            .child(
                button()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .h(px(32.))
                    .rounded_md()
                    .hover(|s| s.bg(|| theme().muted))
                    .accessibility_label(move || {
                        Some(SharedString::from(format!(
                            "{} {}",
                            self.agents.with(Vec::len),
                            tr("Agents selected", "个 Agent")
                        )))
                    })
                    .on_press(move || self.toggle(Menu::Agents))
                    .child(dynamic(move || {
                        view().flex_row().children(
                            self.agents
                                .get()
                                .into_iter()
                                .take(3)
                                .map(|kind| icon(glyph(kind)).size(px(12.))),
                        )
                    }))
                    .child(text(move || self.agents.with(Vec::len).to_string()).text_xs())
                    .child(icon(Lucide::ChevronDown).size(px(12.))),
            )
            .child(
                button()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .h(px(32.))
                    .rounded_md()
                    .hover(|s| s.bg(|| theme().muted))
                    .accessibility_label(move || {
                        Some(SharedString::from(format!(
                            "{} {}",
                            count(),
                            tr("skills", "个技能")
                        )))
                    })
                    .on_press(move || self.toggle(Menu::Skills))
                    .child(icon(Lucide::Puzzle).size(px(14.)))
                    .child(text(move || count().to_string()).text_xs()),
            )
            .child(view().flex_1())
            .child(when(
                || window().width.0 >= 1040.,
                move || {
                    button()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .h(px(32.))
                        .rounded_md()
                        .mr_2()
                        .text_color(|| theme().muted_foreground)
                        .hover(|s| s.bg(|| theme().muted))
                        .on_press(move || self.toggle(Menu::Permissions))
                        .child(icon(Lucide::ShieldCheck).size(px(14.)))
                        .child(
                            text(move || {
                                if self.files.get() == "allow_edits" {
                                    tr("Workspace write access", "可写入工作区")
                                } else {
                                    tr("Read-only files", "只读文件")
                                }
                            })
                            .text_xs(),
                        )
                },
            ))
            .child(send(
                tr("Send task", "发送任务"),
                move || {
                    self.busy.get()
                        || self.agents.with(Vec::is_empty)
                        || self.prompt.with(|v| v.trim().is_empty())
                },
                move || self.submit(),
            ))
    }

    fn menu(self, locked: bool) -> AnyElement {
        dynamic(move || match self.menu.get() {
            Menu::Agents => Some(self.environment(true)),
            Menu::Skills => Some(self.skills(locked).w(px(256.)).ml(px(64.))),
            Menu::Permissions => Some(
                popup()
                    .w(px(256.))
                    .self_end()
                    .mr(px(40.))
                    .child(permissions(
                        tr("File access", "文件访问"),
                        self.files,
                        [
                            (tr("Read-only files", "只读文件"), "read_only"),
                            (tr("Allow file edits", "允许编辑文件"), "allow_edits"),
                        ],
                    ))
                    .child(permissions(
                        tr("Command execution", "命令执行"),
                        self.commands,
                        [
                            (tr("Deny commands", "禁止执行命令"), "deny"),
                            (tr("Ask before commands", "执行前询问"), "ask"),
                            (tr("Allow commands", "允许执行命令"), "allow"),
                        ],
                    )),
            ),
            _ => None,
        })
    }

    fn floating(self) -> View {
        let offset = signal((20f32, 24f32));
        let start = stored(offset.get_untracked());
        view()
            .absolute()
            .right(move || px(offset.get().0))
            .bottom(move || px(offset.get().1))
            .claim_touches(TouchClaim::on_pan(PanActivation::default()))
            .keep_touches(true)
            .on_responder_grant(move |_: &ResponderEvent| {
                start.replace(offset.get_untracked());
            })
            .on_responder_move(move |e: &ResponderEvent| {
                let (x, y) = start.get();
                let width = window().width.0
                    - if crate::desktop::shell::collapsed() {
                        0.
                    } else {
                        287.
                    };
                let right = (x - e.gesture.delta.x.0).clamp(8., (width - 52.).max(8.));
                let bottom = (y - e.gesture.delta.y.0).clamp(8., (window().height.0 - 52.).max(8.));
                offset.set((right, bottom));
            })
            .items_end()
            .gap_3()
            .child(dynamic(move || {
                (self.menu.get() == Menu::Environment).then(|| {
                    let (x, y) = offset.get();
                    let width = window().width.0
                        - if crate::desktop::shell::collapsed() {
                            0.
                        } else {
                            287.
                        };
                    let right = x.min((width - 368.).max(8.));
                    let bottom = if y + 400. < window().height.0 {
                        56.
                    } else {
                        -338.
                    };
                    self.environment(false)
                        .w(px(360.))
                        .absolute()
                        .right(px(right - x))
                        .bottom(px(bottom))
                })
            }))
            .child(
                button()
                    .size(px(44.))
                    .rounded_full()
                    .border_1()
                    .border_color(LINE)
                    .bg(|| theme().background)
                    .shadow_lg()
                    .items_center()
                    .justify_center()
                    .accessibility_label(Some(SharedString::from(tr(
                        "View Agent environment",
                        "查看 Agent 环境",
                    ))))
                    .on_press(move || self.toggle(Menu::Environment))
                    .child(icon(Lucide::SlidersHorizontal))
                    .child(
                        view()
                            .absolute()
                            .right(px(11.))
                            .top(px(6.))
                            .size(px(8.))
                            .rounded_full()
                            .border_1()
                            .border_color(|| theme().background)
                            .bg(rgb(0x27c93f)),
                    ),
            )
    }
}

pub(super) fn floating() -> View {
    Composer::new().floating()
}

pub(in crate::desktop) fn compose() -> AnyElement {
    let c = Composer::new();
    let scope = workspace().get_untracked();
    let locked = scope.is_some();
    let name = scope.as_ref().map(|id| {
        global::<Vec<Workspace>>().with(|spaces| {
            spaces
                .iter()
                .find(|w| &w.id == id)
                .map(|w| w.name.clone())
                .unwrap_or_else(|| id.clone())
        })
    });
    submit(
        move |s| async move {
            match scope {
                Some(id) => s.skills.list_for_workspace(&id).await,
                None => s.skills.list().await,
            }
        },
        move |items| c.skills.set(items),
    );
    view()
        .flex_1()
        .children(
            name.as_ref()
                .map(|name| header(format!("{} / {}", name, tr("New task", "新任务")), None)),
        )
        .child(
            view()
                .flex_1()
                .on_press(move |_: &()| c.menu.set(Menu::Closed)),
        )
        .child(
            view().px_6().pb_6().child(
                view()
                    .w(relative(1.))
                    .max_w(px(720.))
                    .self_center()
                    .gap_2()
                    .child(c.menu(locked))
                    .child(
                        card()
                            .test_id("task-composer")
                            .child(
                                input()
                                    .value(move || c.prompt.get())
                                    .multiline(true)
                                    .submit_behavior(SubmitBehavior::Submit)
                                    .on_submit(move |_: &str| c.submit())
                                    .on_focus(move || c.menu.set(Menu::Closed))
                                    .on_change(move |value: &str| {
                                        c.prompt.set(value.into());
                                        c.menu.set(if value.trim_end().ends_with('/') {
                                            Menu::Agents
                                        } else {
                                            Menu::Closed
                                        });
                                    })
                                    .placeholder(tr(
                                        "Describe a task, type / to select a running Agent",
                                        "描述任务，输入 / 选择已启动的 Agent",
                                    ))
                                    .text_size(px(14.))
                                    .placeholder_color(|| color(MUTED))
                                    .line_height(px(20.))
                                    .text_color(|| theme().foreground)
                                    .h(px(96.))
                                    .px_4()
                                    .pt_4()
                                    .pb_2(),
                            )
                            .child(c.toolbar(locked)),
                    )
                    .child(
                        view()
                            .flex_row()
                            .justify_between()
                            .px_2()
                            .text_color(MUTED)
                            .child(
                                text(tr(
                                    "Enter to send, Shift + Enter for a new line",
                                    "Enter 发送，Shift + Enter 换行",
                                ))
                                .text_size(px(11.))
                                .line_height(px(16.)),
                            )
                            .children(name.map(|name| text(name).text_size(px(11.)))),
                    ),
            ),
        )
        .child(c.floating())
        .into_element()
}
