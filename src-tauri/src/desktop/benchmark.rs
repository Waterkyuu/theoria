//! Native benchmark catalog, workspace mounts and local environment.
mod cases;
mod catalog;
mod editor;
mod runs;

use super::{action, caption, heading, page, primary, refresh, report, request, submit, tr, Page};
use crate::adapters::benchmark_environment::EnvironmentAction;
use crate::domain::benchmark::{
    BenchmarkCheck, BenchmarkDetail, BenchmarkDraft, BenchmarkFile, BenchmarkMount,
    BenchmarkSummary,
};
use nsh_base::{button, popover, theme, PopoverEvent};
use nsh_core::{element::AnyElement, prelude::*};

#[derive(Clone, PartialEq)]
enum Screen {
    Catalog,
    Mounted(BenchmarkMount, Box<BenchmarkDetail>),
    Drafts,
    Editor(Option<Box<BenchmarkDraft>>),
    Import,
    Public,
    Mount(Box<BenchmarkSummary>),
    Overview(Box<BenchmarkDetail>),
    Configure(BenchmarkMount, Box<BenchmarkDetail>),
    Environment,
}

pub(super) fn open_mount(mount: BenchmarkMount) {
    global::<Option<BenchmarkMount>>().set(Some(mount));
    page().set(Page::Benchmarks);
}

fn popup(open: Signal<bool>, trigger: AnyElement, width: f32, body: AnyElement) -> AnyElement {
    popover()
        .open(move || Some(open.get()))
        .on_open_change(move |e: &PopoverEvent| {
            if let PopoverEvent::OpenChange(value, _) = e {
                open.set(*value);
            }
        })
        .align(Align::Start)
        .offset(px(6.))
        .trigger(trigger)
        .child(
            view()
                .w(px(width))
                .p_2()
                .rounded(px(12.))
                .border_1()
                .border_color(|| theme().border)
                .bg(|| theme().background)
                .text_color(|| theme().foreground)
                .shadow_lg()
                .child(body),
        )
        .into_element()
}

pub(super) fn library() -> AnyElement {
    let screen = signal(Screen::Catalog);
    let pending = global::<Option<BenchmarkMount>>();
    if let Some(mount) = pending.get_untracked() {
        pending.set(None);
        submit(
            move |s| async move {
                let detail = s
                    .benchmarks
                    .detail(&mount.benchmark_id, Some(&mount.version_id))
                    .await?;
                Ok((mount, detail))
            },
            move |(mount, detail)| screen.set(Screen::Mounted(mount, Box::new(detail))),
        );
    }
    dynamic(move || {
        let body = match screen.get() {
            Screen::Catalog => return catalog::catalog(screen),
            Screen::Mounted(mount, detail) => overview(screen, *detail, Some(mount)),
            Screen::Drafts => editor::drafts(screen),
            Screen::Editor(draft) => editor::edit(screen, draft.map(|draft| *draft)),
            Screen::Import => editor::import(screen),
            Screen::Public => editor::public(screen),
            Screen::Mount(summary) => catalog::mount(*summary),
            Screen::Overview(detail) => overview(screen, *detail, None),
            Screen::Configure(mount, detail) => runs::configure(mount, *detail),
            Screen::Environment => environment(),
        };
        let back = view()
            .h(px(44.))
            .flex_shrink_0()
            .justify_center()
            .pl(|| px(if super::shell::collapsed() { 128. } else { 24. }))
            .border_b_1()
            .border_color(|| theme().border)
            .child(
                button()
                    .self_start()
                    .on_press(move || screen.set(Screen::Catalog))
                    .child(text(tr("Back to benchmarks", "返回 Benchmark")).text_size(px(14.))),
            );
        view()
            .flex_1()
            .child(back)
            .child(
                view()
                    .flex_1()
                    .w_full()
                    .max_w(px(960.))
                    .self_center()
                    .p(px(40.))
                    .child(body),
            )
            .into_element()
    })
}

fn card(title: String, description: String, buttons: Vec<AnyElement>) -> AnyElement {
    view()
        .p_4()
        .gap_2()
        .rounded_lg()
        .border_1()
        .border_color(|| theme().border)
        .child(
            text(title)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(caption(description))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .children(buttons),
        )
        .into_element()
}

fn pager(index: Signal<u32>, count: usize) -> AnyElement {
    let current = index.get_untracked();
    let mut row = view().flex_row().items_center().gap_2();
    if current > 0 {
        row = row.child(action(tr("Previous", "上一页"), move || {
            index.set(current - 1)
        }));
    }
    if count == 30 {
        row = row.child(action(tr("Next", "下一页"), move || {
            index.set(current + 1)
        }));
    }
    row.into_element()
}

fn asset(file: BenchmarkFile) -> AnyElement {
    let expanded = signal(false);
    view()
        .gap_2()
        .child(action(file.path, move || {
            expanded.set(!expanded.get_untracked())
        }))
        .child(dynamic(move || {
            if !expanded.get() {
                return view().into_element();
            }
            let id = file.asset_id.clone();
            let data = signal(None);
            submit(
                move |s| async move { s.benchmarks.asset_preview(&id).await },
                move |preview| data.set(Some(preview)),
            );
            dynamic(move || {
                let Some(preview) = data.get() else {
                    return caption(tr("Opening file…", "正在打开文件…"));
                };
                view()
                    .gap_2()
                    .child(caption(format!(
                        "{} bytes{}",
                        preview.size_bytes,
                        if preview.truncated {
                            "   ·   truncated"
                        } else {
                            ""
                        }
                    )))
                    .child(
                        text(
                            preview
                                .text
                                .unwrap_or_else(|| tr("Binary file", "二进制文件").into()),
                        )
                        .text_sm(),
                    )
                    .into_element()
            })
        }))
        .into_element()
}

fn overview(
    screen: Signal<Screen>,
    detail: BenchmarkDetail,
    mount: Option<BenchmarkMount>,
) -> AnyElement {
    let summary = detail.summary.clone();
    let mut controls = view().flex_row().flex_wrap().gap_2();
    if let Some(mount) = mount {
        if mount.version_id != summary.version_id {
            let ws = mount.workspace_id.clone();
            let id = mount.id.clone();
            let latest = summary.version_id.clone();
            controls = controls.child(action(
                format!(
                    "{} {}",
                    tr("Update to version", "更新到版本"),
                    summary.version_number
                ),
                move || {
                    let (ws, id, version) = (ws.clone(), id.clone(), latest.clone());
                    submit(
                        move |s| async move { s.benchmarks.update_mount(&ws, &id, &version).await },
                        |mount| {
                            refresh();
                            open_mount(mount);
                        },
                    );
                },
            ));
        }
        let ws = mount.workspace_id.clone();
        let id = mount.id.clone();
        let pin = mount.pinned_at_ms.is_none();
        let target = mount.clone();
        controls = controls.child(action(
            if pin {
                tr("Pin", "置顶")
            } else {
                tr("Unpin", "取消置顶")
            },
            move || {
                let target = target.clone();
                submit(
                    move |s| async move {
                        s.benchmarks
                            .set_mount_pin(&target.workspace_id, &target.id, pin)
                            .await
                    },
                    |mount| {
                        refresh();
                        open_mount(mount);
                    },
                );
            },
        ));
        let suite = detail.clone();
        controls = controls
            .child(primary(
                tr("Configure evaluation", "配置评测"),
                move || screen.set(Screen::Configure(mount.clone(), Box::new(suite.clone()))),
            ))
            .child(action(tr("Unmount", "取消挂载"), move || {
                let ws = ws.clone();
                let id = id.clone();
                super::shell::confirm_remove(
                    tr(
                        "Unmount this benchmark? Existing evaluation results are kept.",
                        "取消挂载此 Benchmark？已有评测结果会保留。",
                    ),
                    move || {
                        submit(
                            move |s| async move { s.benchmarks.unmount(&ws, &id).await },
                            move |_| {
                                refresh();
                                screen.set(Screen::Catalog);
                            },
                        );
                    },
                );
            }));
    } else if !summary.archived {
        let personal = summary.author == "myself";
        let id = summary.id.clone();
        let definition = detail.document.clone();
        controls = controls.child(action(
            if personal {
                tr("Edit", "编辑")
            } else {
                tr("Duplicate", "创建副本")
            },
            move || {
                let id = personal.then(|| id.clone());
                let doc = definition.clone();
                submit(
                    move |s| async move { s.benchmarks.save_draft(None, None, id, doc).await },
                    move |draft| screen.set(Screen::Editor(Some(Box::new(draft)))),
                );
            },
        ));
        if personal {
            let id = summary.id.clone();
            controls = controls.child(action(tr("Archive", "归档"), move || {
                let id = id.clone();
                super::shell::confirm_remove(
                    tr(
                        "Archive this benchmark? Existing mounts and results remain available.",
                        "归档此 Benchmark？已有挂载和结果仍可访问。",
                    ),
                    move || {
                        submit(
                            move |s| async move { s.benchmarks.archive(&id).await },
                            move |_| screen.set(Screen::Catalog),
                        );
                    },
                );
            }));
        }
        let selected = summary.clone();
        controls = controls.child(primary(tr("Mount", "挂载"), move || {
            screen.set(Screen::Mount(Box::new(selected.clone())))
        }));
    }
    let mut content = view()
        .gap_6()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_4()
                .justify_between()
                .child(
                    view()
                        .gap_2()
                        .child(
                            text(detail.document.name)
                                .text_size(px(24.))
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(caption(format!(
                            "{} {} · {}",
                            tr("Version", "版本"),
                            detail.version_number,
                            if summary.author == "myself" {
                                tr("MySelf", "本人")
                            } else {
                                tr("Platform", "平台")
                            }
                        ))),
                )
                .child(controls),
        )
        .child(
            text(detail.document.description)
                .text_size(px(14.))
                .text_color(|| theme().secondary_foreground),
        );
    for case in detail.document.cases {
        let expanded = signal(false);
        let mut body = view().gap_2().child(card(
            case.name,
            case.prompt,
            vec![
                action(tr("Inspect", "查看"), move || {
                    expanded.set(!expanded.get_untracked())
                }),
                caption(format!(
                    "{} min   ·   {} inputs   ·   {} checks",
                    case.timeout_minutes,
                    case.input_files.len(),
                    case.checks.len()
                )),
            ],
        ));
        body = body.child(when(
            move || expanded.get(),
            move || {
                let mut section = view().px_3().gap_2();
                if !case.input_files.is_empty() {
                    section = section
                        .child(caption(tr("Inputs", "输入文件")))
                        .children(case.input_files.iter().cloned().map(asset));
                }
                for check in &case.checks {
                    section = section.child(match check {
                        BenchmarkCheck::Answer { expected } => {
                            caption(format!("Expected answer   ·   {expected}"))
                        }
                        BenchmarkCheck::FileExists { path } => {
                            caption(format!("File exists   ·   {path}"))
                        }
                        BenchmarkCheck::FileText { path, expected } => {
                            caption(format!("Text   ·   {path}\n{expected}"))
                        }
                        BenchmarkCheck::FileJson { path, expected } => {
                            caption(format!("JSON   ·   {path}\n{expected}"))
                        }
                        BenchmarkCheck::Python { script } => view()
                            .gap_1()
                            .child(caption(tr("Python verifier", "Python 校验器")))
                            .child(asset(script.clone()))
                            .into_element(),
                    });
                }
                section
            },
        ));
        content = content.child(body);
    }
    scroll().flex_1().child(content).into_element()
}

fn environment() -> AnyElement {
    let status = signal(String::new());
    let busy = signal(false);
    let inspect = move |action: Option<EnvironmentAction>| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        status.set(tr("Checking dependencies…", "正在检查依赖…").into());
        request(
            move |s| async move {
                match action {
                    Some(action) => s.runs.repair_environment(action).await,
                    None => s.runs.environment().await,
                }
            },
            move |result| {
                busy.set(false);
                match result {
                    Ok(env) => status.set(format!(
                        "Docker  {:?}     ·     Harbor  {:?}     ·     Verifier image  {:?}\nDocker installer    {}",
                        env.docker, env.harbor, env.verifier_image, env.docker_install_url
                    )),
                    Err(error) => {
                        status.set(tr("Setup failed. Check your installation and retry.", "设置失败，请检查安装并重试。").into());
                        report(error);
                    }
                }
            },
        );
    };
    inspect(None);
    view()
        .gap_3()
        .child(heading(tr("Runner environment", "运行环境")))
        .child(text(move || status.get()).text_color(|| theme().foreground))
        .child(caption(tr(
            "Harbor and verifier setup download dependencies to this machine.",
            "设置 Harbor 和校验器时会下载依赖到本机。",
        )))
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(action(tr("Check again", "重新检查"), move || {
                    inspect(None)
                }))
                .child(action(tr("Start Docker", "启动 Docker"), move || {
                    inspect(Some(EnvironmentAction::StartDocker))
                }))
                .child(action(tr("Install Harbor", "安装 Harbor"), move || {
                    inspect(Some(EnvironmentAction::InstallHarbor))
                }))
                .child(action(
                    tr("Prepare verifier", "准备校验器"),
                    move || inspect(Some(EnvironmentAction::PrepareVerifier)),
                )),
        )
        .into_element()
}

pub(super) use runs::detail;

#[cfg(test)]
mod tests {
    use crate::desktop::tests::TestApp;
    use nsh_core::prelude::*;
    use nsh_engine::{EngineConfig, Root};
    use nsh_testing::Headless;

    #[test]
    fn publishing_a_case_makes_it_available_for_a_workspace_run() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<TestApp>()))
            .map_err(|error| error.to_string())?;
        app.set_viewport(size(px(1160.), px(1500.)))?;
        app.wait_for("Add workspace")?;
        app.press("Add workspace")?;
        app.type_text("text:Workspace name", "Evaluation")?;
        app.press("role:button[Create]")?;
        app.wait_for_gone("New workspace", std::time::Duration::from_secs(5))?;
        app.wait_for("Describe a task, type / to select a running Agent")?;
        app.press("Benchmark")?;
        app.press("Add new")?;
        app.wait_for("New benchmark")?;
        app.press("New benchmark")?;
        app.type_text("id:benchmark-name", "Counting")?;
        app.type_text("id:benchmark-description", "Check an answer")?;
        app.press("Create tag")?;
        app.wait_for("id:tag-name")?;
        app.type_text("id:tag-name", "Arithmetic")?;
        app.press("Confirm")?;
        app.wait_for("Arithmetic")?;
        app.type_text("id:case-name", "Addition")?;
        app.type_text("id:case-prompt", "What is two plus two?")?;
        app.type_text("id:expected-answer", "4")?;
        app.press("Publish")?;
        app.wait_for("role:button[Mount]")?;
        app.press("role:button[Mount]")?;
        app.wait_for("id:mount-targets >> role:button[Evaluation]")?;
        app.press("id:mount-targets >> role:button[Evaluation]")?;
        app.wait_for("Configure evaluation")?;
        app.press("Configure evaluation")?;
        app.wait_for("Check and run")?;
        assert!(app.screen().shows("Counting"));
        Ok(())
    }
}
