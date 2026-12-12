//! Local drafts, case editing and reviewed folder imports.
use super::cases::{self, CaseForm};
use super::{card, pager, Screen};
use crate::desktop::{
    action, caption, heading, notify, primary, refresh, report, request, submit, tr,
};
use crate::domain::benchmark::{
    BenchmarkCase, BenchmarkCheck, BenchmarkDocument, BenchmarkDraft, BenchmarkTag,
};
use crate::domain::benchmark_task::BenchmarkRunner;
use nsh_base::{button, input, theme};
use nsh_core::file_dialog::OpenDialog;
use nsh_core::{element::AnyElement, prelude::*};
use nsh_icon::{icon, Icon};
use nsh_icon_lucide::Lucide;

pub(super) fn drafts(screen: Signal<Screen>) -> AnyElement {
    let index = signal(0);
    dynamic(move || {
        let i = index.get();
        let data = signal(None);
        submit(
            move |s| async move {
                let mut rows = Vec::new();
                for id in s.benchmarks.drafts(i).await? {
                    let draft = s.benchmarks.draft(&id).await?;
                    rows.push((
                        id,
                        draft.document.name,
                        draft.revision,
                        draft.document.cases.len(),
                    ));
                }
                Ok(rows)
            },
            move |rows| data.set(Some(rows)),
        );
        dynamic(move || {
            let Some(rows) = data.get() else {
                return caption(tr("Loading drafts…", "正在加载草稿…"));
            };
            let count = rows.len();
            let mut list = view().gap_3();
            if rows.is_empty() {
                list = list.child(caption(tr(
                    "No drafts yet. Create a new benchmark or import a folder.",
                    "暂无草稿，请新建 Benchmark 或导入文件夹。",
                )));
            }
            for (id, name, revision, cases) in rows {
                let open = action(tr("Edit draft", "编辑草稿"), move || {
                    let id = id.clone();
                    submit(
                        move |s| async move { s.benchmarks.draft(&id).await },
                        move |draft| screen.set(Screen::Editor(Some(Box::new(draft)))),
                    );
                });
                list = list.child(card(
                    if name.is_empty() {
                        tr("Untitled", "未命名").into()
                    } else {
                        name
                    },
                    format!("Revision {revision}   ·   {cases} cases"),
                    vec![open],
                ));
            }
            scroll()
                .flex_1()
                .child(list.child(pager(index, count)))
                .into_element()
        })
    })
}

pub(super) fn labeled(
    label: &'static str,
    id: &'static str,
    value: Signal<String>,
    height: f32,
    limit: u32,
) -> AnyElement {
    view()
        .gap(px(8.))
        .child(text(label).text_size(px(14.)).line_height(px(21.)))
        .child(
            input()
                .test_id(id)
                .multiline(height > 40.)
                .max_length(limit)
                .h(px(height))
                .px_3()
                .py_2()
                .text_size(px(14.))
                .text_color(|| theme().foreground)
                .rounded(px(8.))
                .border_1()
                .border_color(|| theme().border)
                .value(move || value.get())
                .on_change(move |v: &str| value.set(v.to_owned())),
        )
        .into_element()
}

const ICONS: [(&str, Icon); 15] = [
    ("Code", Lucide::Code),
    ("Alarm", Lucide::AlarmClock),
    ("Archive", Lucide::Archive),
    ("BookOpen", Lucide::BookOpen),
    ("Bug", Lucide::Bug),
    ("Clock", Lucide::Clock),
    ("Database", Lucide::Database),
    ("FileCheck", Lucide::FileCheck),
    ("Folder", Lucide::Folder),
    ("FolderTree", Lucide::FolderTree),
    ("Globe", Lucide::Globe),
    ("Rocket", Lucide::Rocket),
    ("Tag", Lucide::Tag),
    ("Terminal", Lucide::Terminal),
    ("Target", Lucide::Target),
];

pub(super) fn tag_icon(name: &str) -> Icon {
    ICONS
        .iter()
        .find(|(key, _)| *key == name)
        .map_or(Lucide::Tag, |(_, glyph)| *glyph)
}

fn create_tag(tags: Signal<Vec<BenchmarkTag>>, selected: Signal<Option<String>>) -> AnyElement {
    let open = signal(false);
    let name = signal(String::new());
    let choice = signal("Code");
    let create = move || {
        let value = name.get_untracked();
        let glyph = choice.get_untracked();
        submit(
            move |s| async move { s.benchmarks.create_tag(&value, glyph).await },
            move |tag| {
                tags.update(|rows| rows.push(tag.clone()));
                selected.set(Some(tag.id));
                name.set(String::new());
                open.set(false);
            },
        );
    };
    let trigger = button()
        .rounded_full()
        .border_1()
        .border_color(|| theme().border)
        .h(px(32.))
        .px_3()
        .justify_center()
        .child(
            text(tr("Create tag", "创建标签"))
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM),
        );
    let body = view()
        .p_3()
        .gap_3()
        .child(labeled(
            tr("Tag name", "标签名称"),
            "tag-name",
            name,
            39.,
            40,
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .children(ICONS.map(|(key, glyph)| {
                    button()
                        .w(px(56.))
                        .h(px(36.))
                        .rounded_md()
                        .items_center()
                        .justify_center()
                        .bg(move || {
                            if choice.get() == key {
                                theme().foreground
                            } else {
                                theme().background
                            }
                        })
                        .on_press(move || choice.set(key))
                        .child(icon(glyph).text_color(move || {
                            if choice.get() == key {
                                theme().background
                            } else {
                                theme().foreground
                            }
                        }))
                })),
        )
        .child(
            view()
                .self_end()
                .child(primary(tr("Confirm", "确认"), create)),
        );
    super::popup(open, trigger.into_element(), 360., body.into_element())
}

fn tags(tags: Signal<Vec<BenchmarkTag>>, selected: Signal<Option<String>>) -> AnyElement {
    submit(
        |s| async move { s.benchmarks.tags().await },
        move |rows| tags.set(rows),
    );
    let open = signal(false);
    let trigger = button()
        .max_w(px(384.))
        .h(px(36.))
        .rounded(px(12.))
        .px_3()
        .shadow_sm()
        .bg(|| theme().background)
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            text(move || {
                let id = selected.get();
                tags.with(|rows| {
                    rows.iter()
                        .find(|tag| Some(&tag.id) == id.as_ref())
                        .map(|tag| tag.name.clone())
                        .unwrap_or_else(|| tr("Choose a tag", "选择标签").into())
                })
            })
            .text_size(px(14.))
            .text_color(|| theme().muted_foreground),
        )
        .child(
            icon(Lucide::ChevronDown)
                .size(px(14.))
                .text_color(|| theme().muted_foreground),
        );
    let body = dynamic(move || {
        let mut list = view().gap_1();
        for tag in tags.get() {
            list = list.child(
                button()
                    .h(px(36.))
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .rounded_md()
                    .hover(|s| s.bg(|| theme().muted))
                    .on_press(move || {
                        selected.set(Some(tag.id.clone()));
                        open.set(false);
                    })
                    .child(icon(tag_icon(&tag.icon)))
                    .child(text(tag.name).text_sm()),
            );
        }
        if tags.with(Vec::is_empty) {
            list = list.child(caption(tr("Create a tag first.", "请先创建标签。")));
        }
        list
    });
    view()
        .max_w(px(384.))
        .gap_1()
        .child(
            text(tr("Tag", "标签"))
                .text_size(px(14.))
                .line_height(px(20.)),
        )
        .child(super::popup(open, trigger.into_element(), 384., body))
        .into_element()
}

pub(super) fn public(screen: Signal<Screen>) -> AnyElement {
    let terminal = signal(true);
    let names = signal(String::new());
    let tag = signal(None);
    let options = signal(vec![]);
    let busy = signal(false);
    let add = move || {
        if busy.get_untracked() {
            return;
        }
        let (dataset, version) = if terminal.get_untracked() {
            ("terminal-bench", "2.0")
        } else {
            ("swebench-verified", "1.0")
        };
        let cases = names
            .get_untracked()
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|v| !v.is_empty())
            .map(|name| BenchmarkCase {
                name: name.to_owned(),
                prompt: name.to_owned(),
                timeout_minutes: 30,
                input_files: vec![],
                checks: vec![],
            })
            .collect();
        let doc = BenchmarkDocument {
            schema_version: 1,
            runner: BenchmarkRunner::Harbor {
                dataset: dataset.into(),
                version: version.into(),
            },
            name: format!("{dataset}@{version}"),
            description:
                "Pinned upstream tasks evaluated with their original environment and verifier."
                    .into(),
            tag_id: tag.get_untracked(),
            source: Some("Harbor 0.26.0".into()),
            cases,
        };
        if let Some(issue) = doc.publication_issues().first() {
            notify(format!("{}   ·   {}", issue.field, issue.code));
            return;
        }
        busy.set(true);
        request(
            move |s| async move {
                let draft = s.benchmarks.save_draft(None, None, None, doc).await?;
                s.benchmarks.publish(&draft.id, draft.revision).await
            },
            move |result| {
                busy.set(false);
                match result {
                    Ok(detail) => {
                        refresh();
                        screen.set(Screen::Overview(Box::new(detail)));
                    }
                    Err(e) => report(e),
                }
            },
        );
    };
    let label = tr("Add public benchmark", "添加公开评测");
    let description = tr(
        "Requires Harbor 0.26.0, Docker, and credentials available to the container agent. Setup and results stay local.",
        "需要 Harbor 0.26.0、Docker，以及容器内 Agent 可用的凭证。运行配置和结果保存在本地。");
    scroll()
        .flex_1()
        .child(
            view()
                .gap_4()
                .child(heading(label))
                .child(caption(description))
                .child(action(
                    tr("Set up evaluation environment", "准备评测环境"),
                    move || screen.set(Screen::Environment),
                ))
                .child(caption(tr("Dataset release", "评测集版本")))
                .child(
                    view().flex_row().gap_2().children(
                        [
                            (true, "Terminal-Bench 2.0"),
                            (false, "SWE-bench Verified 1.0"),
                        ]
                        .map(|(id, name)| {
                            crate::desktop::work::option(
                                name,
                                move || terminal.get() == id,
                                move || terminal.set(id),
                            )
                        }),
                    ),
                )
                .child(tags(options, tag))
                .child(labeled(
                    tr("Upstream task names", "上游题目名称"),
                    "task-names",
                    names,
                    112.,
                    13000,
                ))
                .child(caption(tr(
                    "Enter exact task names, separated by commas or newlines.",
                    "填写准确的上游题目名称，用逗号或换行分隔。",
                )))
                .child(primary(label, add)),
        )
        .into_element()
}
pub(super) fn import(screen: Signal<Screen>) -> AnyElement {
    let path = signal(None::<std::path::PathBuf>);
    let selected = signal(None);
    let preview = signal(None);
    scroll()
        .flex_1()
        .child(
            view()
                .gap_3()
                .child(heading(tr(
                    "Import a benchmark folder",
                    "导入 Benchmark 文件夹",
                )))
                .child(action(tr("Choose folder", "选择文件夹"), move || {
                    spawn(async move {
                        match pick_paths(OpenDialog::folders().button_label(tr("Choose", "选择")))
                            .await
                        {
                            Ok(Some(paths)) => path.set(paths.into_iter().next()),
                            Ok(None) => (),
                            Err(_) => notify(
                                tr(
                                    "Could not open the folder picker.",
                                    "无法打开文件夹选择器。",
                                )
                                .into(),
                            ),
                        }
                    });
                }))
                .child(dynamic(move || {
                    path.get().map(|path| caption(path.display().to_string()))
                }))
                .child(tags(signal(vec![]), selected))
                .child(action(tr("Review folder", "预览文件夹"), move || {
                    let Some(value) = path.get_untracked() else {
                        notify(tr("Choose a folder first.", "请先选择文件夹。").into());
                        return;
                    };
                    submit(
                        move |s| async move {
                            s.benchmarks
                                .preview_import(value.clone())
                                .await
                                .map(|data| (value, data))
                        },
                        move |data| preview.set(Some(data)),
                    );
                }))
                .child(dynamic(move || {
                    let Some((folder, data)) = preview.get() else {
                        return caption(tr(
                            "Review files before copying them to local storage.",
                            "复制到本地存储前请检查文件。",
                        ));
                    };
                    if path.get().as_ref() != Some(&folder) {
                        return caption(tr(
                            "Review the new path before importing.",
                            "导入前请检查新路径。",
                        ));
                    }
                    let mut list =
                        view()
                            .gap_2()
                            .child(heading(data.name))
                            .child(caption(format!(
                                "{} cases   ·   {} files",
                                data.cases.len(),
                                data.file_count
                            )));
                    for issue in &data.issues {
                        list = list.child(caption(format!("{}   ·   {}", issue.field, issue.code)));
                    }
                    if data.issues.is_empty() {
                        list = list.child(primary(
                            tr("Copy and open draft", "导入草稿"),
                            move || {
                                let Some(tag) = selected.get_untracked() else {
                                    notify(tr("Choose a category first.", "请先选择分类。").into());
                                    return;
                                };
                                let folder = folder.clone();
                                submit(
                                    move |s| async move {
                                        s.benchmarks.import_folder(folder, &tag).await
                                    },
                                    move |draft| screen.set(Screen::Editor(Some(Box::new(draft)))),
                                );
                            },
                        ));
                    }
                    list.into_element()
                })),
        )
        .into_element()
}

pub(super) fn edit(screen: Signal<Screen>, draft: Option<BenchmarkDraft>) -> AnyElement {
    let save_point = draft
        .as_ref()
        .map(|draft| (draft.id.clone(), draft.revision));
    let target = draft.as_ref().and_then(|draft| draft.benchmark_id.clone());
    let editor_title = draft.as_ref().map_or_else(
        || tr("New benchmark", "新建 Benchmark").to_owned(),
        |draft| {
            if draft.document.name.is_empty() {
                tr("Untitled draft", "未命名草稿").to_owned()
            } else {
                draft.document.name.clone()
            }
        },
    );
    let document = draft
        .map(|draft| draft.document)
        .unwrap_or_else(|| BenchmarkDocument {
            schema_version: 1,
            runner: Default::default(),
            name: String::new(),
            description: String::new(),
            tag_id: None,
            source: None,
            cases: vec![BenchmarkCase {
                name: String::new(),
                prompt: String::new(),
                timeout_minutes: 10,
                input_files: Vec::new(),
                checks: vec![BenchmarkCheck::Answer {
                    expected: String::new(),
                }],
            }],
        });
    let title = signal(document.name);
    let description = signal(document.description);
    let category = signal(document.tag_id);
    let cases = signal(
        document
            .cases
            .into_iter()
            .map(CaseForm::from)
            .collect::<Vec<_>>(),
    );
    let external = matches!(document.runner, BenchmarkRunner::Harbor { .. });
    let busy = signal(false);
    let save = move |publish: bool| {
        if busy.get_untracked() {
            return;
        }
        let mut entries = Vec::new();
        for (i, form) in cases.get_untracked().iter().enumerate() {
            match form.read() {
                Ok(case) => entries.push(case),
                Err(_) => {
                    notify(format!("Enter a timeout in minutes for case {}.", i + 1));
                    return;
                }
            }
        }
        let doc = BenchmarkDocument {
            schema_version: 1,
            name: title.get_untracked(),
            description: description.get_untracked(),
            tag_id: category.get_untracked(),
            runner: document.runner.clone(),
            source: document.source.clone(),
            cases: entries,
        };
        if publish {
            if let Some(issue) = doc.publication_issues().first() {
                notify(format!("{}   ·   {}", issue.field, issue.code));
                return;
            }
        }
        busy.set(true);
        let (id, revision) = save_point.clone().unzip();
        let target = target.clone();
        request(
            move |s| async move { s.benchmarks.save_draft(id, revision, target, doc).await },
            move |result| {
                let draft = match result {
                    Ok(draft) => draft,
                    Err(error) => {
                        busy.set(false);
                        report(error);
                        return;
                    }
                };
                if !publish {
                    busy.set(false);
                    screen.set(Screen::Editor(Some(Box::new(draft))));
                    notify(tr("Draft saved.", "草稿已保存。").into());
                    return;
                }
                let id = draft.id.clone();
                request(
                    move |s| async move { s.benchmarks.publish(&id, draft.revision).await },
                    move |result| {
                        busy.set(false);
                        match result {
                            Ok(detail) => {
                                refresh();
                                screen.set(Screen::Overview(Box::new(detail)));
                            }
                            Err(error) => {
                                screen.set(Screen::Editor(Some(Box::new(draft))));
                                report(error);
                            }
                        }
                    },
                );
            },
        );
    };
    let save_only = save.clone();
    let options = signal(vec![]);
    scroll()
        .flex_1()
        .child(
            view()
                .gap(px(24.))
                .child(
                    text(editor_title)
                        .text_size(px(24.))
                        .line_height(px(36.))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    view()
                        .gap(px(16.))
                        .child(view().self_end().child(create_tag(options, category)))
                        .child(labeled(
                            tr("Name", "名称"),
                            "benchmark-name",
                            title,
                            39.,
                            80,
                        )),
                )
                .child(labeled(
                    tr("Description", "描述"),
                    "benchmark-description",
                    description,
                    81.,
                    1000,
                ))
                .child(tags(options, category))
                .child(cases::form(cases, external))
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .justify_end()
                        .border_t_1()
                        .border_color(|| theme().border)
                        .py_4()
                        .child(action(tr("Save draft", "保存草稿"), move || {
                            save_only(false)
                        }))
                        .child(primary(tr("Publish", "发布"), move || save(true)))
                        .child(when(
                            move || busy.get(),
                            || caption(tr("Saving…", "正在保存…")),
                        )),
                ),
        )
        .into_element()
}
