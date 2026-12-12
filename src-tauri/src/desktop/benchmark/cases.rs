//! Editable case fields stay alive when another case is selected.
use super::editor::labeled;
use crate::desktop::tr;
use crate::desktop::{action, caption, field, notify, primary, report, request, submit};
use crate::domain::benchmark::{BenchmarkCase, BenchmarkCheck, BenchmarkFile};
use nsh_base::{button, input, theme};
use nsh_core::{file_dialog::OpenDialog, prelude::*};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct CaseForm {
    /// Name used to identify the case in the matrix.
    name: Signal<String>,
    /// Agent instruction, or external task description.
    prompt: Signal<String>,
    /// Editable minutes before numeric validation.
    timeout: Signal<String>,
    /// Assets copied into the baseline, identified by managed IDs.
    files: Signal<Vec<BenchmarkFile>>,
    /// Each expected result can be edited independently.
    checks: Signal<Vec<CheckForm>>,
}

#[derive(Clone, PartialEq)]
enum CheckForm {
    Answer(Signal<String>),
    Exists(Signal<String>),
    Text(Signal<String>, Signal<String>),
    Json(Signal<String>, Signal<String>),
    Python(BenchmarkFile),
}

impl From<BenchmarkCheck> for CheckForm {
    fn from(check: BenchmarkCheck) -> Self {
        match check {
            BenchmarkCheck::Answer { expected } => Self::Answer(signal(expected)),
            BenchmarkCheck::FileExists { path } => Self::Exists(signal(path)),
            BenchmarkCheck::FileText { path, expected } => {
                Self::Text(signal(path), signal(expected))
            }
            BenchmarkCheck::FileJson { path, expected } => {
                Self::Json(signal(path), signal(expected))
            }
            BenchmarkCheck::Python { script } => Self::Python(script),
        }
    }
}

impl From<&CheckForm> for BenchmarkCheck {
    fn from(check: &CheckForm) -> Self {
        match check {
            CheckForm::Answer(value) => Self::Answer {
                expected: value.get_untracked(),
            },
            CheckForm::Exists(path) => Self::FileExists {
                path: path.get_untracked(),
            },
            CheckForm::Text(path, value) => Self::FileText {
                path: path.get_untracked(),
                expected: value.get_untracked(),
            },
            CheckForm::Json(path, value) => Self::FileJson {
                path: path.get_untracked(),
                expected: value.get_untracked(),
            },
            CheckForm::Python(script) => Self::Python {
                script: script.clone(),
            },
        }
    }
}

impl From<BenchmarkCase> for CaseForm {
    fn from(case: BenchmarkCase) -> Self {
        Self {
            name: signal(case.name),
            prompt: signal(case.prompt),
            timeout: signal(case.timeout_minutes.to_string()),
            files: signal(case.input_files),
            checks: signal(case.checks.into_iter().map(CheckForm::from).collect()),
        }
    }
}

impl CaseForm {
    pub(super) fn read(&self) -> Result<BenchmarkCase, std::num::ParseIntError> {
        Ok(BenchmarkCase {
            name: self.name.get_untracked(),
            prompt: self.prompt.get_untracked(),
            timeout_minutes: self.timeout.get_untracked().trim().parse()?,
            input_files: self.files.get_untracked(),
            checks: self
                .checks
                .with_untracked(|checks| checks.iter().map(BenchmarkCheck::from).collect()),
        })
    }
}

fn multiline(placeholder: &'static str, value: Signal<String>) -> AnyElement {
    input()
        .multiline(true)
        .placeholder(placeholder)
        .value(move || value.get())
        .on_change(move |v: &str| value.set(v.to_owned()))
        .h(px(90.))
        .p_3()
        .border_1()
        .border_color(|| theme().input)
        .rounded_md()
        .text_sm()
        .text_color(|| theme().foreground)
        .into_element()
}

fn attach(done: impl FnOnce(BenchmarkFile) + 'static) {
    spawn(async move {
        let path = match pick_paths(OpenDialog::files().button_label("Import")).await {
            Ok(Some(paths)) => paths.into_iter().next(),
            Ok(None) => None,
            Err(_) => {
                notify(tr("Could not open the file picker.", "无法打开文件选择器。").into());
                return;
            }
        };
        let Some(path) = path else {
            return;
        };
        let Some(name) = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
        else {
            notify(tr("Choose a file with a UTF-8 name.", "请使用 UTF-8 文件名。").into());
            return;
        };
        submit(
            move |s| async move { s.benchmarks.import_asset(path, &name).await },
            done,
        );
    });
}

fn text_asset(case: CaseForm) -> AnyElement {
    let expanded = signal(false);
    let form = when(
        move || expanded.get(),
        move || {
            let path = signal(String::new());
            let body = signal(String::new());
            let saving = signal(false);
            let save = move || {
                if saving.get_untracked() {
                    return;
                }
                let name = path.get_untracked();
                if case.files.with_untracked(|files| {
                    files
                        .iter()
                        .any(|file| file.path.to_lowercase() == name.to_lowercase())
                }) {
                    notify(
                        tr(
                            "A file with this path is already attached.",
                            "已添加相同路径的文件。",
                        )
                        .into(),
                    );
                    return;
                }
                saving.set(true);
                let text = body.get_untracked();
                request(
                    move |s| async move { s.benchmarks.save_text_asset(&name, &text).await },
                    move |result| {
                        saving.set(false);
                        match result {
                            Ok(file) => {
                                case.files.update(|files| files.push(file));
                                expanded.set(false);
                            }
                            Err(error) => report(error),
                        }
                    },
                );
            };
            view()
                .gap_2()
                .child(field(tr("Relative file path", "相对文件路径"), path))
                .child(multiline(tr("File contents", "文件内容"), body))
                .child(primary(tr("Save input file", "保存输入文件"), save))
        },
    );
    view()
        .gap_2()
        .child(action(
            tr("Create text file", "新建文本文件"),
            move || expanded.set(!expanded.get_untracked()),
        ))
        .child(form)
        .into_element()
}

fn checks(case: CaseForm, owner: Owner) -> AnyElement {
    let add = move |check: BenchmarkCheck| {
        owner.run(|| case.checks.update(|checks| checks.push(check.into())))
    };
    view()
        .gap_2()
        .child(caption(tr("Checks", "校验规则")))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(action(tr("Answer", "答案"), move || {
                    add(BenchmarkCheck::Answer {
                        expected: String::new(),
                    })
                }))
                .child(action(tr("File exists", "文件存在"), move || {
                    add(BenchmarkCheck::FileExists {
                        path: String::new(),
                    })
                }))
                .child(action(tr("File text", "文件文本"), move || {
                    add(BenchmarkCheck::FileText {
                        path: String::new(),
                        expected: String::new(),
                    })
                }))
                .child(action(tr("File JSON", "文件 JSON"), move || {
                    add(BenchmarkCheck::FileJson {
                        path: String::new(),
                        expected: String::new(),
                    })
                }))
                .child(action(tr("Python script", "Python 脚本"), move || {
                    attach(move |script| add(BenchmarkCheck::Python { script }))
                })),
        )
        .child(dynamic(move || {
            case.checks
                .get()
                .into_iter()
                .enumerate()
                .map(|(i, check)| {
                    let (title, body) = match check {
                        CheckForm::Answer(value) => (
                            tr("Final answer", "最终答案"),
                            labeled(
                                tr("Expected answer", "预期答案"),
                                "expected-answer",
                                value,
                                60.,
                                65536,
                            ),
                        ),
                        CheckForm::Exists(path) => (
                            tr("File exists", "文件存在"),
                            field(tr("Relative path", "相对路径"), path),
                        ),
                        CheckForm::Text(path, value) => (
                            tr("File text", "文件文本"),
                            view()
                                .gap_2()
                                .child(field(tr("Relative path", "相对路径"), path))
                                .child(multiline(tr("Expected text", "预期文本"), value))
                                .into_element(),
                        ),
                        CheckForm::Json(path, value) => (
                            tr("File JSON", "文件 JSON"),
                            view()
                                .gap_2()
                                .child(field(tr("Relative path", "相对路径"), path))
                                .child(multiline(tr("Expected JSON", "预期 JSON"), value))
                                .into_element(),
                        ),
                        CheckForm::Python(file) => {
                            (tr("Python script", "Python 脚本"), super::asset(file))
                        }
                    };
                    view()
                        .gap_2()
                        .p_3()
                        .rounded_md()
                        .border_1()
                        .border_color(|| theme().border)
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(caption(title))
                                .child(view().flex_1())
                                .child(action(tr("Remove check", "移除校验"), move || {
                                    case.checks.update(|checks| {
                                        checks.remove(i);
                                    })
                                })),
                        )
                        .child(body)
                })
                .collect::<Vec<_>>()
        }))
        .into_element()
}

pub(super) fn form(cases: Signal<Vec<CaseForm>>, external: bool) -> AnyElement {
    let owner = Owner::current();
    let create = move || {
        if cases.with_untracked(Vec::len) >= 100 {
            notify(
                tr(
                    "A benchmark can have up to 100 cases.",
                    "最多可创建 100 个 Case。",
                )
                .into(),
            );
            return;
        }
        let case = BenchmarkCase {
            name: String::new(),
            prompt: String::new(),
            timeout_minutes: 10,
            input_files: vec![],
            checks: if external {
                vec![]
            } else {
                vec![BenchmarkCheck::Answer {
                    expected: String::new(),
                }]
            },
        };
        owner.run(|| cases.update(|all| all.push(case.into())));
    };
    let help = tr(
        "Add public starting files and one or more automatic checks. All checks must pass.",
        "添加公开起始文件及一条或多条自动验证，所有验证均需通过。",
    );
    let title = view()
        .gap(px(8.))
        .child(
            text("Cases")
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(18.))
                .line_height(px(28.)),
        )
        .child(
            text(help)
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(|| theme().muted_foreground),
        );
    let cards = dynamic(move || {
        cases
            .get()
            .into_iter()
            .enumerate()
            .map(|(i, case)| {
                let remove = move || {
                    crate::desktop::shell::confirm_remove(
                        tr("Remove this case from the draft?", "从草稿中删除此 Case？"),
                        move || {
                            cases.update(|items| {
                                items.remove(i);
                            });
                        },
                    )
                };
                let mut body = view()
                    .gap(px(24.))
                    .p(px(16.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(|| theme().border)
                    .child(
                        view()
                            .flex_row()
                            .justify_between()
                            .items_center()
                            .child(
                                text(format!("Cases {}", i + 1))
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::SEMIBOLD),
                            )
                            .child(
                                button()
                                    .on_press(remove)
                                    .h(px(32.))
                                    .px_3()
                                    .rounded_full()
                                    .justify_center()
                                    .bg(rgb(0xff383c))
                                    .child(
                                        text(tr("Remove case", "删除 Case"))
                                            .text_size(px(14.))
                                            .text_color(rgb(0xffffff))
                                            .font_weight(FontWeight::MEDIUM),
                                    ),
                            ),
                    )
                    .child(labeled(
                        tr("Case name", "Case 名称"),
                        "case-name",
                        case.name,
                        39.,
                        120,
                    ))
                    .child(labeled(
                        tr("Task requirements", "任务要求"),
                        "case-prompt",
                        case.prompt,
                        102.,
                        16000,
                    ))
                    .child(view().max_w(px(240.)).child(labeled(
                        tr("Time limit (minutes)", "限时（分钟）"),
                        "case-timeout",
                        case.timeout,
                        39.,
                        2,
                    )));
                if !external {
                    body = body
                        .child(
                            view()
                                .gap_2()
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            text(tr("Starting files", "起始文件"))
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD),
                                        )
                                        .child(action(
                                            tr("Add input file", "添加输入文件"),
                                            move || {
                                                attach(move |file| {
                                                    case.files.update(|files| {
                                                        files.retain(|old| {
                                                            old.path.to_lowercase()
                                                                != file.path.to_lowercase()
                                                        });
                                                        files.push(file);
                                                    })
                                                })
                                            },
                                        )),
                                )
                                .child(dynamic(move || {
                                    case.files
                                        .get()
                                        .into_iter()
                                        .enumerate()
                                        .map(|(i, file)| {
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .gap_2()
                                                .child(view().flex_1().child(super::asset(file)))
                                                .child(action(tr("Delete", "删除"), move || {
                                                    case.files.update(|files| {
                                                        files.remove(i);
                                                    })
                                                }))
                                        })
                                        .collect::<Vec<_>>()
                                }))
                                .child(text_asset(case)),
                        )
                        .child(checks(case, owner));
                }
                body
            })
            .collect::<Vec<_>>()
    });
    view()
        .gap(px(24.))
        .child(title)
        .child(cards)
        .child(
            view()
                .self_start()
                .child(action(tr("Add case", "添加 Case"), create)),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::element::{create_root, Runtime};

    #[test]
    fn editing_a_case_preserves_other_checks_and_managed_file_ids() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let mut original = BenchmarkCase {
            name: "Report".into(),
            prompt: "Write a report".into(),
            timeout_minutes: 10,
            input_files: vec![BenchmarkFile {
                path: "data/report.txt".into(),
                asset_id: "asset-input".into(),
            }],
            checks: vec![
                BenchmarkCheck::FileJson {
                    path: "report.json".into(),
                    expected: "{}".into(),
                },
                BenchmarkCheck::FileText {
                    path: "report.txt".into(),
                    expected: "ok".into(),
                },
                BenchmarkCheck::Python {
                    script: BenchmarkFile {
                        path: "check.py".into(),
                        asset_id: "asset-check".into(),
                    },
                },
            ],
        };
        let (owner, form) = create_root(|| CaseForm::from(original.clone()));
        form.timeout.set(String::new());
        assert!(form.read().is_err());
        form.timeout.set("30".into());
        form.prompt.set("Update the report".into());
        original.timeout_minutes = 30;
        original.prompt = "Update the report".into();
        assert_eq!(form.read().expect("valid case"), original);
        owner.dispose();
    }
}
