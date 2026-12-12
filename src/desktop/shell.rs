//! Native navigation and workspace management.
mod board;
pub(super) use board::board;

use super::{
    action, caption, content, field, notify, page, refresh, request, revision, submit, tr,
    workspace, Page,
};
use crate::domain::{
    task::{Task, TaskKind, TaskStatus},
    workspace::{Workspace, WorkspaceSourceKind},
};
use nsh_base::{alert_dialog, button, popover, theme, PopoverEvent};
use nsh_core::{file_dialog::OpenDialog, prelude::*};
use nsh_icon::{icon, labeled_icon, Icon};
use nsh_icon_lucide::Lucide;
use std::path::PathBuf;

const SOFT: AdaptiveColor = AdaptiveColor {
    light: rgb(0xfafafa).to_hsla(),
    dark: rgb(0x191919).to_hsla(),
};
const LINE: AdaptiveColor = AdaptiveColor {
    light: rgb(0xe5e5e5).to_hsla(),
    dark: rgb(0x303030).to_hsla(),
};
const MUTE: AdaptiveColor = AdaptiveColor {
    light: rgb(0xa3a3a3).to_hsla(),
    dark: rgb(0x8f8f8f).to_hsla(),
};

#[derive(Default, Clone, Copy)]
struct Sidebar {
    /// Tracks the title bar's reserved space as the navigation pane hides.
    hidden: bool,
}

pub(super) fn collapsed() -> bool {
    global::<Sidebar>().get().hidden
}

fn icon_button(symbol: Icon, label: impl Into<String>, click: impl Fn() + 'static) -> AnyElement {
    view()
        .role(AccessibilityRole::Button)
        .label(label.into())
        .rounded(px(4.0))
        .text_color(MUTE)
        .hover(|s| s.bg(LINE).text_color(|| theme().foreground))
        .on_press(click)
        .child(icon(symbol))
        .into_element()
}

fn new_task() {
    select_workspace(None);
}

fn select_workspace(id: Option<String>) {
    batch(|| {
        workspace().set(id);
        page().set(Page::Compose);
    });
}

pub(super) fn shell() -> impl IntoElement {
    let spaces = global::<Vec<Workspace>>();
    let history = signal(Vec::<Task>::new());
    let creating = signal(false);
    let folders = signal(true);
    let recent = signal(true);
    effect(move || {
        revision().get();
        submit(
            |s| async move { s.workspaces.list().await },
            move |items| {
                if spaces.with_untracked(|old| *old != items) {
                    spaces.set(items);
                }
            },
        );
        submit(
            |s| async move { s.tasks.list(None).await },
            move |items| history.set(items),
        );
    });
    let sidebar = view()
        .test_id("sidebar")
        .w(px(287.))
        .bg(SOFT)
        .border_r_1()
        .border_r_color(LINE)
        .style_when(collapsed, |s| s.hidden())
        .child(
            scroll().flex_1().child(
                view()
                    .px(px(14.))
                    .child(
                        view()
                            .h(px(44.))
                            .flex_row()
                            .items_center()
                            .justify_end()
                            .window_drag(true)
                            .child(icon_button(
                                Lucide::PanelLeft,
                                tr("Collapse sidebar", "收起侧边栏"),
                                || global::<Sidebar>().set(Sidebar { hidden: true }),
                            )),
                    )
                    .child(
                        view().h(px(38.)).justify_center().items_start().child(
                            button().on_press(new_task).child(
                                text("theoria")
                                    .font_family("Georgia")
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(20.)),
                            ),
                        ),
                    )
                    .child(
                        view()
                            .mt(px(9.))
                            .gap(px(4.))
                            .child(nav(Lucide::Target, tr("New Task", "新任务"), Page::Compose))
                            .child(nav(
                                Lucide::Terminal,
                                tr("Agent access", "Agent 接入"),
                                Page::Agents,
                            ))
                            .child(nav(
                                Lucide::Puzzle,
                                tr("Skill Library", "技能库"),
                                Page::Skills,
                            ))
                            .child(nav(
                                Lucide::ChartColumn,
                                tr("Benchmark", "基准测试"),
                                Page::Benchmarks,
                            ))
                            .child(nav(
                                Lucide::Columns3,
                                tr("Run board", "运行看板"),
                                Page::Board,
                            )),
                    )
                    .child(view().mt(px(16.)).child(section(
                        tr("WORKSPACES", "工作区"),
                        folders,
                        tr("Add workspace", "添加工作区"),
                        move || creating.set(true),
                    )))
                    .child(when(
                        move || folders.get(),
                        move || {
                            dynamic(move || {
                                spaces
                                    .get()
                                    .into_iter()
                                    .map(workspace_row)
                                    .collect::<Vec<_>>()
                            })
                        },
                    ))
                    .child(section(
                        tr("Recent", "最近"),
                        recent,
                        tr("Recent New Task", "最近 新任务"),
                        new_task,
                    ))
                    .child(when(
                        move || recent.get(),
                        move || {
                            dynamic(move || {
                                history.get().into_iter().map(task_row).collect::<Vec<_>>()
                            })
                        },
                    )),
            ),
        )
        .child(view().px(px(18.)).pb(px(11.)).pt_1().child(nav(
            Lucide::Settings,
            tr("App settings", "应用设置"),
            Page::Settings,
        )));
    view()
        .flex_1()
        .flex_row()
        .bg(|| theme().background)
        .text_color(|| theme().foreground)
        .child(sidebar)
        .child(content())
        .child(when(collapsed, || {
            view()
                .absolute()
                .left(px(96.))
                .top(px(14.))
                .z_index(10)
                .child(icon_button(
                    Lucide::PanelLeft,
                    tr("Expand sidebar", "展开侧边栏"),
                    || global::<Sidebar>().set(Sidebar::default()),
                ))
        }))
        .child(when(
            move || creating.get(),
            move || create_workspace(creating),
        ))
        .child(dynamic(|| global::<Option<Edit>>().get().map(edit_dialog)))
}

fn section(
    name: &'static str,
    open: Signal<bool>,
    label: &'static str,
    add: impl Fn() + 'static,
) -> AnyElement {
    view()
        .h(px(34.))
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            button()
                .flex_row()
                .items_center()
                .gap_1()
                .text_color(MUTE)
                .on_press(move || open.update(|v| *v = !*v))
                .child(
                    text(name)
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(MUTE),
                )
                .child(
                    icon(move || {
                        if open.get() {
                            Lucide::ChevronDown
                        } else {
                            Lucide::ChevronRight
                        }
                    })
                    .text_color(MUTE),
                ),
        )
        .child(icon_button(Lucide::Plus, label, add))
        .into_element()
}

fn nav(symbol: Icon, label: &'static str, target: Page) -> AnyElement {
    let current = target.clone();
    let size = if target == Page::Settings { 14. } else { 16. };
    let active = computed(move || {
        if current == Page::Compose {
            workspace().with(Option::is_none)
                && matches!(page().get(), Page::Compose | Page::Work(_))
        } else {
            page().get() == current
        }
    });
    button()
        .h(px(36.))
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .rounded(px(8.))
        .style_when(move || active.get(), |s| s.bg(LINE))
        .hover(|s| s.bg(LINE))
        .on_press(move || {
            if target == Page::Compose {
                new_task()
            } else {
                page().set(target.clone())
            }
        })
        .child(icon(symbol))
        .child(
            text(label)
                .flex_1()
                .text_size(px(size))
                .number_of_lines(1)
                .style_when(move || active.get(), |s| s.font_weight(FontWeight::MEDIUM)),
        )
        .into_element()
}

fn workspace_row(space: Workspace) -> AnyElement {
    let open = signal(true);
    let hover = signal(false);
    let id = stored(space.id.clone());
    let active = computed(move || workspace().with(|value| value.as_ref() == Some(&id.get())));
    view()
        .child(
            view()
                .h(px(32.))
                .flex_row()
                .items_center()
                .gap_2()
                .pr_2()
                .rounded(px(8.))
                .on_mouse_enter(move |_: &MouseEvent| hover.set(true))
                .on_mouse_leave(move |_: &MouseEvent| hover.set(false))
                .hover(|s| s.bg(LINE))
                .style_when(move || active.get(), |s| s.bg(LINE))
                .child(
                    button()
                        .flex_1()
                        .h_full()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .on_press(move || {
                            if active.get_untracked() && page().get_untracked() == Page::Compose {
                                open.update(|v| *v = !*v);
                            } else {
                                open.set(true);
                                select_workspace(Some(id.get()));
                            }
                        })
                        .child(icon(move || {
                            if open.get() {
                                Lucide::FolderOpen
                            } else {
                                Lucide::Folder
                            }
                        }))
                        .child(
                            text(space.name.clone())
                                .flex_1()
                                .number_of_lines(1)
                                .text_size(px(16.)),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .opacity(move || if hover.get() { 1.0_f32 } else { 0. })
                        .child(icon_button(
                            Lucide::Plus,
                            format!("{} {}", space.name, tr("New Task", "新任务")),
                            move || select_workspace(Some(id.get())),
                        ))
                        .child(actions(Item::Workspace(space))),
                ),
        )
        .child(when(move || open.get(), move || workspace_tree(id.get())))
        .into_element()
}

fn group(
    symbol: Icon,
    label: &'static str,
    open: Signal<bool>,
    count: impl Fn() -> String + 'static,
) -> AnyElement {
    button()
        .h(px(32.))
        .flex_row()
        .items_center()
        .pl_6()
        .pr_2()
        .gap_2()
        .rounded(px(8.))
        .hover(|s| s.bg(LINE))
        .on_press(move || open.update(|v| *v = !*v))
        .child(icon(symbol))
        .child(text(label).text_size(px(16.)).flex_1())
        .child(text(count).text_size(px(12.)).text_color(MUTE))
        .into_element()
}

fn workspace_tree(id: String) -> AnyElement {
    let tasks = signal(Vec::<Task>::new());
    let mounts = signal(Vec::<(String, crate::domain::benchmark::BenchmarkMount)>::new());
    let skills = signal(Vec::<String>::new());
    let show_tasks = signal(true);
    let show_mounts = signal(false);
    let show_skills = signal(false);
    let id = stored(id);
    effect(move || {
        revision().get();
        let key = id.get();
        submit(
            move |s| async move { s.tasks.list(Some(&key)).await },
            move |items| tasks.set(items),
        );
        let key = id.get();
        submit(
            move |s| async move { s.skills.list_for_workspace(&key).await },
            move |items| skills.set(items.into_iter().map(|v| v.folder_name).collect()),
        );
        let key = id.get();
        submit(
            move |s| async move {
                let mut names = Vec::new();
                for mount in s.benchmarks.mounts(&key, 0).await? {
                    names.push((
                        s.benchmarks
                            .detail(&mount.benchmark_id, Some(&mount.version_id))
                            .await?
                            .summary
                            .name,
                        mount,
                    ));
                }
                Ok(names)
            },
            move |items| mounts.set(items),
        );
    });
    let link = move |name: String, mount: Option<crate::domain::benchmark::BenchmarkMount>| {
        button()
            .h(px(32.))
            .pl(px(48.))
            .pr_2()
            .justify_center()
            .rounded(px(8.))
            .hover(|s| s.bg(LINE))
            .on_press(move || {
                batch(|| {
                    workspace().set(Some(id.get()));
                    if let Some(ref mount) = mount {
                        super::benchmark::open_mount(mount.clone());
                    } else {
                        page().set(Page::Skills);
                    }
                })
            })
            .child(text(name).number_of_lines(1))
    };
    view()
        .child(group(
            Lucide::Target,
            tr("Tasks", "任务"),
            show_tasks,
            move || tasks.with(Vec::len).to_string(),
        ))
        .child(when(
            move || show_tasks.get(),
            move || dynamic(move || tasks.get().into_iter().map(task_row).collect::<Vec<_>>()),
        ))
        .child(group(
            Lucide::Columns3,
            tr("Benchmarks", "基准测试"),
            show_mounts,
            move || mounts.with(Vec::len).to_string(),
        ))
        .child(when(
            move || show_mounts.get(),
            move || {
                dynamic(move || {
                    mounts
                        .get()
                        .into_iter()
                        .map(|(name, mount)| link(name, Some(mount)))
                        .collect::<Vec<_>>()
                })
            },
        ))
        .child(group(
            Lucide::Puzzle,
            tr("Mounted skills", "已挂载技能"),
            show_skills,
            move || skills.with(Vec::len).to_string(),
        ))
        .child(when(
            move || show_skills.get(),
            move || {
                dynamic(move || {
                    skills
                        .get()
                        .into_iter()
                        .map(|name| link(name, None))
                        .collect::<Vec<_>>()
                })
            },
        ))
        .into_element()
}

fn task_row(task: Task) -> AnyElement {
    let scope = task.workspace_id.clone();
    let indent = if scope.is_some() { 48. } else { 8. };
    let route = match task.kind {
        TaskKind::Work => Page::Work(task.id.clone()),
        TaskKind::Benchmark => Page::Benchmark(task.id.clone()),
    };
    let current = route.clone();
    let hover = signal(false);
    let pinned = task.pinned_at_ms.is_some();
    view()
        .flex_row()
        .pr_2()
        .items_center()
        .rounded(px(8.))
        .hover(|s| s.bg(LINE))
        .style_when(move || page().get() == current, |s| s.bg(LINE))
        .on_mouse_enter(move |_: &MouseEvent| hover.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hover.set(false))
        .child(
            button()
                .h(px(32.))
                .flex_1()
                .min_w(px(0.))
                .pl(px(indent))
                .justify_center()
                .on_press(move || {
                    batch(|| {
                        workspace().set(scope.clone());
                        page().set(route.clone());
                    })
                })
                .child(
                    text(task.title.clone())
                        .number_of_lines(1)
                        .text_size(px(16.))
                        .font_weight(FontWeight::MEDIUM),
                ),
        )
        .child(
            view()
                .opacity(move || if hover.get() || pinned { 1.0_f32 } else { 0. })
                .child(actions(Item::Task(task))),
        )
        .into_element()
}

#[derive(Clone)]
enum Item {
    Workspace(Workspace),
    Task(Task),
}

#[derive(Clone)]
enum Edit {
    Rename(Item),
    Remove(Item),
}

fn actions(item: Item) -> AnyElement {
    let target = global::<Option<Edit>>();
    let open = signal(false);
    let owner = Owner::current();
    let (name, pin, can_remove) = match &item {
        Item::Workspace(w) => (&w.name, w.pinned_at_ms.is_none(), true),
        Item::Task(t) => (
            &t.title,
            t.pinned_at_ms.is_none(),
            t.kind == TaskKind::Work
                || matches!(
                    t.status,
                    TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Stopped
                ),
        ),
    };
    let trigger = button().child(
        labeled_icon(
            if pin { Lucide::Ellipsis } else { Lucide::Pin },
            format!("{} {}", tr("More actions for", "更多操作"), name),
        )
        .text_color(MUTE),
    );
    let item = stored(item);
    let row = |glyph: Icon, label: &'static str| {
        button()
            .flex_row()
            .gap_2()
            .items_center()
            .h(px(34.))
            .px_2()
            .rounded_md()
            .hover(|s| s.bg(SOFT))
            .child(icon(glyph))
            .child(text(label).text_sm())
    };
    let pin_button = if pin {
        row(Lucide::Pin, tr("Pin", "置顶"))
    } else {
        row(Lucide::PinOff, tr("Unpin", "取消置顶"))
    };
    let menu = view()
        .w(px(180.))
        .bg(|| theme().background)
        .rounded(px(12.))
        .border_1()
        .border_color(LINE)
        .p_1()
        .shadow_lg()
        .child(pin_button.on_press(move || {
            let entry = item.get();
            owner.run(|| {
                submit(
                    move |s| async move {
                        match entry {
                            Item::Workspace(w) => {
                                s.workspaces.set_pin(&w.id, pin).await?;
                            }
                            Item::Task(t) => {
                                s.tasks.set_pin(&t.id, pin).await?;
                            }
                        }
                        Ok(())
                    },
                    |()| refresh(),
                )
            });
            open.set(false);
        }))
        .child(
            row(Lucide::SquarePen, tr("Rename", "重命名")).on_press(move || {
                target.set(Some(Edit::Rename(item.get())));
                open.set(false);
            }),
        )
        .children(if let Item::Workspace(space) = item.get() {
            Some(
                row(Lucide::FolderOpen, tr("Open folder", "打开文件夹")).on_press(move || {
                    let path = space.source_path.clone();
                    owner.run(|| {
                        spawn(async move {
                            if open_path(path).await.is_err() {
                                notify(
                                    tr("Could not open this folder.", "无法打开此文件夹。").into(),
                                );
                            }
                        });
                    });
                    open.set(false);
                }),
            )
        } else {
            None
        })
        .children(can_remove.then(|| {
            row(
                Lucide::Trash,
                if matches!(item.get(), Item::Workspace(_)) {
                    tr("Remove", "移除")
                } else {
                    tr("Delete", "删除")
                },
            )
            .border_t_1()
            .border_color(LINE)
            .text_color(|| theme().destructive)
            .on_press(move || {
                target.set(Some(Edit::Remove(item.get())));
                open.set(false);
            })
        }));
    popover()
        .open(move || Some(open.get()))
        .on_open_change(move |event: &PopoverEvent| {
            if let PopoverEvent::OpenChange(value, _) = event {
                open.set(*value);
            }
        })
        .align(Align::End)
        .offset(px(6.))
        .trigger(trigger.into_element())
        .child(menu)
        .into_element()
}

fn edit_dialog(edit: Edit) -> AnyElement {
    let close = || global::<Option<Edit>>().set(None);
    let (label, description, button_label, field_label, initial, confirmation) = match &edit {
        Edit::Rename(item) => {
            let (title, label, name) = match item {
                Item::Workspace(w) => (
                    tr("Rename Workspace", "重命名工作区"),
                    tr("Workspace name", "工作区名称"),
                    &w.name,
                ),
                Item::Task(t) => (
                    tr("Rename Task", "重命名任务"),
                    tr("Task name", "任务名称"),
                    &t.title,
                ),
            };
            (
                title,
                tr("Set a new name for “{}”.", "为“{}”设置新名称").replace("{}", name),
                tr("Save", "保存"),
                Some(label.to_owned()),
                name.clone(),
                None,
            )
        }
        Edit::Remove(Item::Workspace(w)) => {
            let managed = w.source_kind == WorkspaceSourceKind::Managed;
            let description = if managed {
                tr(
                    "Tasks, Skill mounts, and the platform-managed template directory for “{}” will be permanently deleted. Enter the Workspace name to confirm.",
                    "“{}”的任务、技能挂载和平台托管模板目录都会被永久删除。请输入工作区名称确认",
                )
            } else {
                tr(
                    "Tasks and Skill mounts for “{}” will be deleted. The original local folder will not be changed or deleted.",
                    "“{}”的任务和技能挂载会被删除，本地原文件夹不会被修改或删除",
                )
            };
            (
                tr("Remove Workspace?", "移除工作区？"),
                description.replace("{}", &w.name),
                tr("Remove Workspace", "移除工作区"),
                managed.then(|| tr("Enter {} to confirm", "输入 {} 以确认").replace("{}", &w.name)),
                String::new(),
                managed.then(|| w.name.clone()),
            )
        }
        Edit::Remove(Item::Task(t)) => (
            tr("Delete Task?", "删除任务？"),
            tr(
                "“{}”, its isolated run directories, and result files will be permanently deleted. This cannot be undone.",
                "“{}”及其隔离运行目录和结果文件会被永久删除，此操作无法撤销",
            )
            .replace("{}", &t.title),
            tr("Delete Task", "删除任务"),
            None,
            String::new(),
            None,
        ),
    };
    let input = signal(initial);
    let required = stored(confirmation);
    let rename = matches!(&edit, Edit::Rename(_));
    let busy = signal(false);
    let error = signal(None::<String>);
    let invalid = move || {
        busy.get()
            || input.with(|v| {
                if rename {
                    v.trim().is_empty()
                } else {
                    required.get().is_some_and(|expected| expected != *v)
                }
            })
    };
    let apply = move || {
        if invalid() {
            return;
        }
        busy.set(true);
        let edit = edit.clone();
        let value = input.get_untracked();
        request(
            move |s| async move {
                match &edit {
                    Edit::Rename(Item::Workspace(w)) => {
                        s.workspaces.rename(&w.id, value).await?;
                    }
                    Edit::Rename(Item::Task(t)) => {
                        s.tasks.rename(&t.id, value).await?;
                    }
                    Edit::Remove(Item::Workspace(w)) => {
                        s.workspace_cleanup
                            .remove_workspace(
                                &w.id,
                                w.source_kind == WorkspaceSourceKind::Managed && value == w.name,
                            )
                            .await?
                    }
                    Edit::Remove(Item::Task(t)) => s.task_cleanup.delete_task(&t.id).await?,
                }
                Ok(edit)
            },
            move |outcome| {
                busy.set(false);
                match outcome {
                    Ok(change) => {
                        match change {
                            Edit::Remove(Item::Workspace(w))
                                if workspace().get_untracked() == Some(w.id.clone()) =>
                            {
                                new_task()
                            }
                            Edit::Remove(Item::Task(t)) if matches!(page().get_untracked(), Page::Work(id) | Page::Benchmark(id) if id == t.id) => {
                                page().set(Page::Compose)
                            }
                            _ => (),
                        }
                        refresh();
                        close();
                    }
                    Err(e) => error.set(Some(crate::error::DisplayError::from(e).message)),
                }
            },
        );
    };
    let body = view()
        .gap_3()
        .child(
            text(label)
                .text_size(px(20.))
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(caption(description))
        .children(field_label.map(|name| {
            view()
                .gap_1()
                .child(text(name).text_sm())
                .child(field("", input))
        }))
        .child(dynamic(move || {
            error
                .get()
                .map(|msg| text(msg).text_sm().text_color(|| theme().destructive))
        }))
        .child(
            view()
                .flex_row()
                .justify_end()
                .gap_2()
                .child(action(tr("Cancel", "取消"), close))
                .child(
                    button()
                        .disabled(invalid)
                        .disabled_style(|s| s.opacity(0.45))
                        .on_press(apply)
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(move || {
                            if rename {
                                theme().primary
                            } else {
                                theme().destructive
                            }
                        })
                        .child(
                            text(button_label)
                                .text_sm()
                                .text_color(|| theme().primary_foreground),
                        ),
                ),
        );
    dialog_frame(close, body.into_element())
}

fn dialog_frame(close: impl Fn() + Copy + 'static, body: AnyElement) -> AnyElement {
    view()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .z_index(50)
        .items_center()
        .justify_center()
        .child(
            view()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom_0()
                .bg(rgba(0x00000066))
                .on_press(close),
        )
        .child(
            view()
                .rounded(px(16.))
                .bg(|| theme().background)
                .w(px(480.))
                .p_6()
                .gap_4()
                .child(body)
                .child(view().absolute().top_4().right_4().child(icon_button(
                    Lucide::X,
                    tr("Close", "关闭"),
                    close,
                ))),
        )
        .into_element()
}

fn create_workspace(open: Signal<bool>) -> AnyElement {
    let name = signal(String::new());
    let folder = signal(None::<PathBuf>);
    let external = signal(false);
    let saving = signal(false);
    let failed = signal(false);
    let choose = move || {
        spawn(async move {
            match pick_paths(
                OpenDialog::folders()
                    .title(tr("Choose a Workspace folder", "选择 Workspace 文件夹")),
            )
            .await
            {
                Ok(Some(paths)) => folder.set(paths.into_iter().next()),
                Ok(None) => (),
                Err(_) => failed.set(true),
            }
        });
    };
    let invalid = move || {
        saving.get()
            || if external.get() {
                folder.with(Option::is_none)
            } else {
                name.with(|n| n.trim().is_empty())
            }
    };
    let save = move || {
        if invalid() {
            return;
        }
        let mut name = name.get_untracked().trim().to_owned();
        let path = if external.get_untracked() {
            folder.get_untracked()
        } else {
            None
        };
        saving.set(true);
        request(
            move |s| async move {
                if let Some(path) = path {
                    if name.is_empty() {
                        name = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                    }
                    s.workspaces.register_external(name, path).await
                } else {
                    s.workspaces.create_managed(name).await
                }
            },
            move |result| {
                saving.set(false);
                match result {
                    Ok(space) => {
                        refresh();
                        select_workspace(Some(space.id));
                        open.set(false);
                    }
                    Err(_) => failed.set(true),
                }
            },
        );
    };
    let tabs = view().flex_row().rounded(px(10.)).bg(SOFT).p_1().children(
        [
            (true, tr("Import local", "导入本地")),
            (false, tr("Platform managed", "平台托管")),
        ]
        .map(|(value, title)| {
            button()
                .flex_1()
                .rounded(px(8.))
                .py_2()
                .items_center()
                .on_press(move || external.set(value))
                .style_when(
                    move || external.get() == value,
                    |s| s.bg(|| theme().background).shadow_sm(),
                )
                .child(text(title).text_size(px(14.)))
        }),
    );
    let body = view()
        .gap_3()
        .child(
            text(tr("New workspace", "新建工作区"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(20.)),
        )
        .child(caption(tr(
            "Choose a Workspace source and set its name",
            "选择工作区来源并设置名称",
        )))
        .child(text(tr("Workspace source", "工作区来源")).text_sm())
        .child(tabs)
        .child(text(tr("Workspace name", "工作区名称")).text_sm())
        .child(
            nsh_base::input()
                .value(move || name.get())
                .on_change(move |s: &str| name.set(s.into()))
                .on_submit(move |_: &str| save())
                .placeholder(tr("Workspace name", "工作区名称"))
                .border_1()
                .border_color(LINE)
                .rounded_md()
                .px_3()
                .py_2(),
        )
        .child(when(
            move || external.get(),
            move || {
                view()
                    .gap_1()
                    .child(text(tr("Source folder", "源文件夹")).text_sm())
                    .child(
                        button()
                            .on_press(choose)
                            .border_1()
                            .border_color(LINE)
                            .h(px(96.))
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .gap_2()
                            .child(icon(Lucide::FolderPlus))
                            .child(
                                text(move || {
                                    folder.get().map_or_else(
                                        || tr("Choose local folder", "选择本地文件夹").to_owned(),
                                        |path| path.display().to_string(),
                                    )
                                })
                                .text_sm(),
                            ),
                    )
            },
        ))
        .child(when(
            move || failed.get(),
            || {
                text(tr(
                    "Workspace creation failed. Check the name and folder path",
                    "创建工作区失败，请检查名称和目录路径",
                ))
                .text_sm()
                .text_color(|| theme().destructive)
            },
        ))
        .child(
            view()
                .flex_row()
                .justify_end()
                .gap_2()
                .child(action(tr("Cancel", "取消"), move || open.set(false)))
                .child(
                    button()
                        .disabled(invalid)
                        .on_press(save)
                        .rounded_md()
                        .px_3()
                        .py_2()
                        .bg(|| theme().primary)
                        .disabled_style(|s| s.opacity(0.45))
                        .child(
                            text(tr("Create", "创建"))
                                .text_sm()
                                .text_color(|| theme().primary_foreground),
                        ),
                ),
        );
    dialog_frame(move || open.set(false), body.into_element())
}
pub(super) fn confirm_remove(message: &'static str, remove: impl FnOnce() + 'static) {
    let answer = alert_dialog()
        .title(tr("Confirm removal", "确认移除"))
        .description(message)
        .cancel("cancel", tr("Cancel", "取消"))
        .destructive("remove", tr("Remove", "移除"))
        .show();
    spawn(async move {
        match answer.await {
            Ok(result) if result.action.as_deref() == Some("remove") => remove(),
            Ok(_) => (),
            Err(_) => notify(tr("Could not open confirmation.", "无法打开确认对话框。").into()),
        }
    });
}
