//! Launch an immutable benchmark matrix and follow its persisted trials.
use crate::desktop::work::{option, product, PRODUCTS};
use crate::desktop::{
    action, caption, field, heading, notify, page, primary, refresh, report, request, submit, tr,
    workspace, Page, Services,
};
use crate::domain::{
    agent_kind::AgentKind,
    benchmark::{BenchmarkDetail, BenchmarkMount},
    benchmark_task::{
        BenchmarkAgentProfile, BenchmarkCaseExecution, BenchmarkRerunConfiguration,
        BenchmarkRunOptions, BenchmarkRunner, BenchmarkTaskConfiguration, BenchmarkTaskDetail,
    },
    task::{TaskPermissions, TaskStatus},
};
use crate::error::AppError;
use crate::services::agent_runtime::AgentRuntimeCaches;
use nsh_base::theme;
use nsh_core::{element::AnyElement, prelude::*};
use nsh_icon::icon;
use nsh_icon_lucide::Lucide;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn caches(services: &Services) -> AgentRuntimeCaches {
    AgentRuntimeCaches {
        codex: services.codex.clone(),
        claude: services.claude.clone(),
    }
}

fn launch_key() -> Result<String, AppError> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| AppError::WorkerFailed)?;
    Ok(format!(
        "desktop-{}-{}",
        std::process::id(),
        stamp.as_nanos()
    ))
}

pub(super) fn configure(mount: BenchmarkMount, detail: BenchmarkDetail) -> AnyElement {
    let busy = signal(false);
    let edit = signal(false);
    let commands = signal("deny");
    let repetitions = signal(1u32);
    let feedback = signal(String::new());
    let mut agents = Vec::new();
    let mut cases = Vec::new();
    let harbor = matches!(detail.document.runner, BenchmarkRunner::Harbor { .. });
    let mut form = view()
        .gap_3()
        .child(heading(detail.document.name))
        .child(caption(format!(
            "Version {}   ·   {} cases   ·   {:?}",
            detail.version_number,
            detail.document.cases.len(),
            detail.document.runner
        )))
        .child(caption(if harbor {
            tr(
                "Choose agents and specify each Harbor model.",
                "选择 Agent 并指定各自的 Harbor 模型。",
            )
        } else {
            tr(
                "Choose agents. Leave model and mode blank to use local defaults.",
                "选择 Agent。模型和模式留空时，使用本地默认配置。",
            )
        }));
    for kind in PRODUCTS {
        if harbor && kind == AgentKind::WorkBuddy {
            continue;
        }
        let selected = signal(kind == AgentKind::Codex);
        let model = signal(String::new());
        let mode = signal(String::new());
        agents.push((kind, selected, model, mode));
        form = form.child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(view().w(px(140.0)).child(option(
                    product(kind),
                    move || selected.get(),
                    move || selected.set(!selected.get_untracked()),
                )))
                .child(view().flex_1().child(field(tr("Model", "模型"), model)))
                .child(view().flex_1().child(field(tr("Mode", "模式"), mode))),
        );
    }
    form = form
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(option(
                    tr("Allow file edits", "允许编辑文件"),
                    move || edit.get(),
                    move || edit.set(!edit.get_untracked()),
                ))
                .child(caption(tr("Commands", "命令执行")))
                .children(
                    [
                        ("deny", tr("Deny", "禁止执行命令")),
                        ("ask", tr("Ask", "执行前询问")),
                        ("allow", tr("Allow", "允许执行命令")),
                    ]
                    .map(|(mode, label)| {
                        option(
                            label,
                            move || commands.get() == mode,
                            move || commands.set(mode),
                        )
                    }),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(caption(tr("Repetitions", "重复次数")))
                .child(action(tr("Fewer", "减少"), move || {
                    repetitions.update(|n| *n = (*n - 1).max(1))
                }))
                .child(text(move || repetitions.get().to_string()))
                .child(action(tr("More", "增加"), move || {
                    repetitions.update(|n| *n = (*n + 1).min(10))
                })),
        )
        .child(caption(tr("Cases", "评测用例")));
    for case in detail.document.cases {
        let selected = signal(true);
        cases.push(selected);
        form = form.child(option(
            format!("{}   ·   {} min", case.name, case.timeout_minutes),
            move || selected.get(),
            move || selected.set(!selected.get_untracked()),
        ));
    }
    let launch = move || {
        if busy.get_untracked() {
            return;
        }
        if workspace().get_untracked().as_ref() != Some(&mount.workspace_id) {
            notify(
                tr(
                    "The workspace changed. Open its mounted benchmark to configure a run.",
                    "工作区已更改，请打开已挂载的 Benchmark 配置评测。",
                )
                .into(),
            );
            return;
        }
        let mut profiles = Vec::new();
        let mut agent_kinds = Vec::new();
        let optional = |value: Signal<String>| {
            let trimmed = value.get_untracked().trim().to_owned();
            (!trimmed.is_empty()).then_some(trimmed)
        };
        for &(kind, selected, model, mode) in &agents {
            if selected.get_untracked() {
                agent_kinds.push(kind);
                profiles.push(BenchmarkAgentProfile {
                    agent_kind: kind.as_str().into(),
                    model: optional(model),
                    mode: optional(mode),
                    ..Default::default()
                });
            }
        }
        let selected = cases
            .iter()
            .enumerate()
            .filter_map(|(i, active)| active.get_untracked().then_some(i))
            .collect::<Vec<_>>();
        if profiles.is_empty() || selected.is_empty() {
            notify(
                tr(
                    "Select at least one agent and one case.",
                    "请至少选择一个 Agent 和一个 Case。",
                )
                .into(),
            );
            return;
        }
        if harbor && profiles.iter().any(|profile| profile.model.is_none()) {
            notify(
                tr(
                    "Each Harbor profile needs a model.",
                    "请为每个 Harbor 配置指定模型。",
                )
                .into(),
            );
            return;
        }
        let configuration = BenchmarkTaskConfiguration {
            workspace_id: mount.workspace_id.clone(),
            mount_id: mount.id.clone(),
            expected_version_id: mount.version_id.clone(),
            agent_kinds,
            permissions: TaskPermissions {
                file_access: if edit.get_untracked() {
                    "allow_edits"
                } else {
                    "read_only"
                }
                .into(),
                command_execution: commands.get_untracked().into(),
            },
            run_options: BenchmarkRunOptions {
                case_positions: (selected.len() != cases.len()).then_some(selected),
                profiles,
                repetitions: repetitions.get_untracked(),
                runner: detail.document.runner.clone(),
            },
        };
        busy.set(true);
        feedback.set(
            tr(
                "Checking agents and dependencies…",
                "正在检查 Agent 和依赖…",
            )
            .into(),
        );
        request(
            move |s| async move { s.runs.preview_with_runtime(configuration, caches(&s)).await },
            move |result| {
                let preview = match result {
                    Ok(p) => p,
                    Err(e) => {
                        busy.set(false);
                        feedback.set(String::new());
                        report(e);
                        return;
                    }
                };
                if !preview.issues.is_empty() {
                    let issues = preview
                        .issues
                        .iter()
                        .map(|issue| {
                            let source = issue
                                .agent_kind
                                .map(product)
                                .map(String::from)
                                .or_else(|| issue.case_position.map(|i| format!("Case {}", i + 1)))
                                .unwrap_or_else(|| tr("Environment", "环境").to_owned());
                            format!("{source}   ·   {:?}", issue.kind)
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    feedback.set(issues);
                    busy.set(false);
                    return;
                }
                feedback.set(tr("Starting benchmark…", "正在启动评测…").into());
                request(
                    move |s| async move {
                        s.runs
                            .start_and_execute(preview.configuration, &launch_key()?, caches(&s))
                            .await
                    },
                    move |result| {
                        busy.set(false);
                        feedback.set(String::new());
                        match result {
                            Ok(run) => open(run),
                            Err(e) => report(e),
                        }
                    },
                );
            },
        );
    };
    scroll()
        .flex_1()
        .child(
            form.child(
                view()
                    .flex_row()
                    .gap_2()
                    .items_center()
                    .child(icon(Lucide::Play))
                    .child(primary(tr("Check and run", "检查并开始评测"), launch)),
            )
            .child(text(move || feedback.get()).text_color(|| theme().muted_foreground)),
        )
        .into_element()
}

fn open(run: BenchmarkTaskDetail) {
    refresh();
    page().set(Page::Benchmark(run.task.id));
}

fn active(run: &BenchmarkTaskDetail) -> bool {
    matches!(
        run.task.status,
        TaskStatus::Preparing | TaskStatus::Running | TaskStatus::Waiting
    )
}

pub(in crate::desktop) fn detail(id: String) -> AnyElement {
    let data = signal(None::<BenchmarkTaskDetail>);
    let loading = signal(false);
    let offset = signal(0usize);
    let selected = signal(None::<String>);
    let owner = Owner::current();
    let load = move || {
        if loading.get_untracked() {
            return;
        }
        loading.set(true);
        let id = id.clone();
        owner.run(|| {
            request(
                move |s| async move { s.runs.get(&id).await },
                move |result| {
                    loading.set(false);
                    match result {
                        Ok(run) => {
                            let finished = data
                                .with_untracked(|old| old.as_ref().is_some_and(active))
                                && !active(&run);
                            data.set(Some(run));
                            if finished {
                                refresh();
                            }
                        }
                        Err(error) => report(error),
                    }
                },
            )
        });
    };
    load();
    // Limit reads to one in flight at two-second intervals during active runs.
    let poll = load.clone();
    set_interval(Duration::from_secs(2), move || {
        if data.with_untracked(|run| run.as_ref().is_some_and(active)) {
            poll();
        }
    });
    view()
        .flex_1()
        .p_5()
        .gap_3()
        .child(
            view()
                .flex_row()
                .gap_2()
                .items_center()
                .child(icon(Lucide::ChartNoAxesColumn))
                .child(heading(tr("Benchmark results", "评测结果")))
                .child(view().flex_1())
                .child(action("Benchmarks", || page().set(Page::Benchmarks)))
                .child(action(tr("Refresh", "刷新"), load)),
        )
        .child(scroll().flex_1().child(dynamic(move || {
            data.with(|run| match run {
                Some(run) => results(run, selected, offset),
                None => caption(tr("Waiting for benchmark results…", "正在等待评测结果…")),
            })
        })))
        .into_element()
}

fn results(
    run: &BenchmarkTaskDetail,
    selected: Signal<Option<String>>,
    offset: Signal<usize>,
) -> AnyElement {
    let id = run.task.id.clone();
    let mut header = view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(view().flex_1().child(heading(run.benchmark_name.clone())));
    let busy = signal(false);
    if active(run) {
        header = header.child(action(tr("Stop run", "取消运行"), move || {
            let id = id.clone();
            submit(
                move |s| async move { s.runs.cancel(&id).await },
                |_| refresh(),
            );
        }));
    } else {
        if run.completion_reason.as_deref() == Some("interrupted") {
            let id = id.clone();
            header = header.child(action(
                tr("Resume", "继续未完成的试验"),
                move || {
                    if busy.get_untracked() {
                        return;
                    }
                    busy.set(true);
                    let id = id.clone();
                    request(
                        move |s| async move { s.runs.resume_and_execute(&id, caches(&s)).await },
                        move |result| {
                            busy.set(false);
                            match result {
                                Ok(run) => open(run),
                                Err(e) => report(e),
                            }
                        },
                    );
                },
            ));
        }
        let kinds = unique_agents(run.agents.iter().map(|agent| agent.agent_kind));
        let permissions = run.permissions.clone();
        let restore = signal(false);
        header = header.child(dynamic(move || {
            let restore_mount = restore.get();
            let permissions = permissions.clone();
            let kinds = kinds.clone();
            let id = id.clone();
            primary(
                if restore_mount {
                    tr("Restore mount and rerun", "恢复挂载并重新运行")
                } else {
                    tr("Rerun", "重新运行")
                },
                move || {
                    if busy.get_untracked() {
                        return;
                    }
                    busy.set(true);
                    let config = BenchmarkRerunConfiguration {
                        source_task_id: id.clone(),
                        agent_kinds: kinds.clone(),
                        run_options: None,
                        permissions: permissions.clone(),
                        restore_mount,
                    };
                    request(
                        move |s| async move {
                            s.runs
                                .rerun_and_execute(config, &launch_key()?, caches(&s))
                                .await
                        },
                        move |result| {
                            busy.set(false);
                            match result {
                                Ok(run) => open(run),
                                Err(AppError::BenchmarkMountRequired) => restore.set(true),
                                Err(e) => report(e),
                            }
                        },
                    );
                },
            )
        }));
    }
    let mut list = view().gap_3().child(header).child(caption(format!(
        "v{}   ·   {}   ·   {} cases   ·   {} trials   ·   {}   ·   commands {}",
        run.version_number,
        run.task.status.as_str(),
        run.cases.len(),
        run.executions.len(),
        run.permissions.file_access,
        run.permissions.command_execution
    )));
    for agent in &run.agents {
        let trials = run
            .executions
            .iter()
            .filter(|trial| trial.task_agent_id == agent.id);
        let finished = trials
            .clone()
            .filter(|trial| trial.phase == "finished")
            .count();
        let passed = trials
            .clone()
            .filter(|trial| trial.verdict.as_deref() == Some("passed"))
            .count();
        let label = agent.profile.model.as_deref().unwrap_or("default model");
        list = list.child(
            view().p_3().bg(|| theme().muted).rounded_lg().child(
                text(format!(
                    "{}   ·   {}    {passed} passed    {finished}/{} finished",
                    product(agent.agent_kind),
                    label,
                    trials.count()
                ))
                .text_sm()
                .text_color(|| theme().foreground),
            ),
        );
    }
    let skip = offset.get();
    let current = selected.get();
    for trial in run.executions.iter().skip(skip).take(20) {
        let Some(case) = run.cases.iter().find(|case| case.id == trial.task_case_id) else {
            continue;
        };
        let Some(agent) = run
            .agents
            .iter()
            .find(|agent| agent.id == trial.task_agent_id)
        else {
            continue;
        };
        let expanded = current.as_ref() == Some(&trial.id);
        let trial_id = trial.id.clone();
        let status = trial
            .verdict
            .as_ref()
            .or(trial.termination_reason.as_ref())
            .unwrap_or(&trial.phase);
        list = list.child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    view()
                        .flex_1()
                        .child(text(case.content.name.clone()).text_sm()),
                )
                .child(caption(format!(
                    "{}   ·   #{}   ·   {}",
                    product(agent.agent_kind),
                    trial.attempt,
                    status
                )))
                .child(action(
                    if expanded {
                        tr("Close", "关闭")
                    } else {
                        tr("Inspect", "查看")
                    },
                    move || selected.set((!expanded).then(|| trial_id.clone())),
                )),
        );
        if expanded {
            list = list.child(trial_detail(
                run.task.id.clone(),
                trial,
                &case.content.prompt,
            ));
        }
    }
    let mut pager = view().flex_row().gap_2();
    if skip > 0 {
        pager = pager.child(action(tr("Previous", "上一页"), move || {
            offset.set(skip - 20)
        }));
    }
    if skip + 20 < run.executions.len() {
        pager = pager.child(action(tr("Next", "下一页"), move || {
            offset.set(skip + 20)
        }));
    }
    list.child(pager).into_element()
}

fn trial_detail(task: String, trial: &BenchmarkCaseExecution, prompt: &str) -> AnyElement {
    let mut body = view()
        .border_1()
        .border_color(|| theme().border)
        .rounded_lg()
        .p_3()
        .gap_2()
        .child(caption(prompt.to_owned()));
    if let Some(metrics) = &trial.metrics {
        let tokens = metrics.token_usage.as_ref().map_or_else(
            || "unreported".into(),
            |usage| usage.total_tokens.to_string(),
        );
        body = body.child(caption(format!(
            "{} ms   ·   Tokens {}   ·   {} tool calls",
            metrics.total_duration_ms, tokens, metrics.tool_call_count
        )));
    }
    if let Some(response) = &trial.response_text {
        body = body.child(
            text(response.clone())
                .text_sm()
                .text_color(|| theme().foreground),
        );
    }
    if let Some(report) = &trial.report {
        for check in &report.checks {
            body = body.child(caption(format!(
                "{}   ·   {}   ·   {}",
                check.kind,
                if check.passed {
                    tr("Passed", "通过")
                } else {
                    tr("Failed", "失败")
                },
                check.message
            )));
        }
    }
    if trial.phase == "finished" {
        let files = signal(None);
        let preview = signal(None);
        let key = (task, trial.id.clone());
        let ids = key.clone();
        body = body
            .child(action(tr("Inspect files", "查看文件"), move || {
                let (task, id) = ids.clone();
                submit(
                    move |s| async move { s.runs.execution_artifacts(&task, &id).await },
                    move |rows| files.set(Some(rows)),
                );
            }))
            .child(dynamic(move || {
                let Some(rows) = files.get() else {
                    return view().into_element();
                };
                if rows.is_empty() {
                    return caption(tr("No file changes.", "文件没有变化。"));
                }
                let mut list = view().gap_1();
                for file in rows {
                    let ids = key.clone();
                    let title = format!(
                        "{}   ·   {}   ·   {} bytes",
                        file.path, file.change, file.size_bytes
                    );
                    if file.change == "deleted" {
                        list = list.child(caption(title));
                        continue;
                    }
                    list = list.child(action(title, move || {
                        let (task, id) = ids.clone();
                        let path = file.path.clone();
                        submit(
                            move |s| async move {
                                s.runs.execution_artifact_preview(&task, &id, &path).await
                            },
                            move |data| preview.set(Some(data)),
                        );
                    }));
                }
                list.into_element()
            }))
            .child(dynamic(move || {
                preview.get().map(|file| {
                    view()
                        .gap_2()
                        .child(caption(format!(
                            "{}{}",
                            file.path,
                            if file.truncated {
                                "   ·   truncated"
                            } else {
                                ""
                            }
                        )))
                        .child(
                            text(
                                file.text
                                    .unwrap_or_else(|| tr("Binary file", "二进制文件").into()),
                            )
                            .text_sm(),
                        )
                })
            }));
    }
    body.into_element()
}

/// Historical runs can contain multiple model profiles for the same product.
fn unique_agents(kinds: impl IntoIterator<Item = AgentKind>) -> Vec<AgentKind> {
    let mut unique = Vec::new();
    for kind in kinds {
        if !unique.contains(&kind) {
            unique.push(kind);
        }
    }
    unique
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rerun_preserves_product_order_without_repeating_multi_model_agents() {
        let kinds = unique_agents([AgentKind::Claude, AgentKind::Codex, AgentKind::Claude]);
        assert_eq!(kinds, vec![AgentKind::Claude, AgentKind::Codex]);
    }
}
