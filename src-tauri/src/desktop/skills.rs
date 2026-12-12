//! The managed skills library. Only the managed copy is edited.
use super::{
    action, caption, field, header, heading, notify, primary, refresh, report, request, revision,
    shell::confirm_remove, submit, tr,
};
use crate::domain::{
    skill::{EditorSkillFiles, Skill, SkillSourceType},
    workspace::Workspace,
};
use nsh_base::{button, input, theme};
use nsh_core::{file_dialog::OpenDialog, prelude::*};
use nsh_icon::{icon, labeled_icon};
use nsh_icon_lucide::Lucide;
use std::collections::HashSet;

#[derive(Clone, PartialEq)]
enum Screen {
    List,
    Git,
    New,
    Edit(Option<String>, EditorSkillFiles),
}

#[derive(Default, Clone, PartialEq)]
struct Library {
    /// Skills stored in the managed library.
    skills: Vec<Skill>,
    /// Each available workspace and its mounted skill identifiers.
    mounts: Vec<(Workspace, HashSet<String>)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Menu {
    Closed,
    Add,
    Create,
    Filter,
}

pub(super) fn library() -> AnyElement {
    let screen = signal(Screen::List);
    dynamic(move || match screen.get() {
        Screen::List => list(screen),
        Screen::Git => git_import(screen),
        Screen::New => editor(screen, None),
        Screen::Edit(id, files) => editor(screen, Some((id, files))),
    })
}

fn labels() -> [&'static str; 5] {
    [
        tr("All", "全部"),
        tr("Mounted", "已挂载"),
        "Git",
        tr("Platform created", "平台创建"),
        tr("File import", "文件导入"),
    ]
}

fn source(kind: SkillSourceType) -> usize {
    match kind {
        SkillSourceType::Git => 2,
        SkillSourceType::Platform => 3,
        SkillSourceType::LocalFolder => 4,
    }
}

fn list(screen: Signal<Screen>) -> AnyElement {
    let data = signal(Library::default());
    let query = signal(String::new());
    let filter = signal(0usize);
    let page = signal(0usize);
    let selected = signal(HashSet::<String>::new());
    let managing = signal(None::<String>);
    let menu = signal(Menu::Closed);
    effect(move || {
        revision().get();
        submit(
            |s| async move {
                let skills = s.skills.list().await?;
                let mut mounts = Vec::new();
                for space in s.workspaces.list().await? {
                    let ids = s
                        .skills
                        .list_for_workspace(&space.id)
                        .await?
                        .into_iter()
                        .map(|skill| skill.id)
                        .collect();
                    mounts.push((space, ids));
                }
                Ok(Library { skills, mounts })
            },
            move |items| data.set(items),
        );
    });
    let title = tr("Skills", "技能");
    let description = tr(
        "A reusable library of capabilities. Mount a skill into one or more Workspaces when needed",
        "可复用的能力库。需要时可将技能挂载到一个或多个工作区",
    );
    let controls = view()
        .flex_row()
        .items_start()
        .justify_between()
        .gap_6()
        .child(
            view().flex_1().gap_2().child(heading(title)).child(
                text(description)
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .text_color(|| theme().secondary_foreground),
            ),
        )
        .child(
            button()
                .flex_row()
                .items_center()
                .gap_1()
                .h(px(36.))
                .px_4()
                .rounded(px(8.))
                .bg(|| theme().primary)
                .text_color(|| theme().primary_foreground)
                .on_press(move || menu.set(Menu::Add))
                .child(icon(Lucide::Plus))
                .child(
                    text(tr("Add skill", "添加技能"))
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM),
                ),
        );
    let search = view()
        .mt(px(18.))
        .flex_row()
        .gap_2()
        .child(
            input()
                .placeholder(tr(
                    "Search by name, source, or capability",
                    "按名称、来源或能力搜索",
                ))
                .on_change(move |v: &str| {
                    query.set(v.to_owned());
                    page.set(0);
                })
                .value(move || query.get())
                .h(px(40.))
                .flex_1()
                .max_w(px(520.))
                .px(px(14.))
                .text_sm()
                .text_color(|| theme().foreground)
                .placeholder_color(|| {
                    if dark() {
                        rgb(0x8f8f8f).to_hsla()
                    } else {
                        rgb(0xa3a3a3).to_hsla()
                    }
                })
                .border_1()
                .border_color(|| theme().border)
                .rounded(px(8.))
                .bg(|| theme().card)
                .shadow_sm(),
        )
        .child(
            button()
                .size(px(40.))
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .border_1()
                .border_color(|| theme().border)
                .on_press(move || menu.set(Menu::Filter))
                .child(labeled_icon(
                    Lucide::ListFilter,
                    tr("Filter skills", "筛选技能"),
                )),
        );
    let chips = view().flex_row().flex_wrap().gap_2().mt(px(14.)).children(
        labels().into_iter().enumerate().map(|(i, label)| {
            button()
                .rounded_full()
                .h(px(30.))
                .justify_center()
                .px_3()
                .bg(move || {
                    if filter.get() == i {
                        theme().primary
                    } else {
                        theme().muted
                    }
                })
                .on_press(move || {
                    filter.set(i);
                    page.set(0);
                })
                .child(
                    text(label)
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || {
                            if filter.get() == i {
                                theme().primary_foreground
                            } else {
                                theme().secondary_foreground
                            }
                        }),
                )
        }),
    );
    let table = dynamic(move || {
        let needle = query.get().trim().to_lowercase();
        let active = filter.get();
        data.with(|library| {
            let rows = library
                .skills
                .iter()
                .filter_map(|skill| {
                    let count = library
                        .mounts
                        .iter()
                        .filter(|(_, ids)| ids.contains(&skill.id))
                        .count();
                    let origin = source(skill.source_type);
                    let matches = active == 0 || (active == 1 && count > 0) || active == origin;
                    (matches
                        && [
                            skill.folder_name.as_str(),
                            &skill.display_name,
                            &skill.description,
                            labels()[origin],
                        ]
                        .iter()
                        .any(|v| v.to_lowercase().contains(&needle)))
                    .then_some((skill, count))
                })
                .collect::<Vec<_>>();
            let pages = rows.len().div_ceil(8);
            let current = page.get().min(pages.saturating_sub(1));
            let visible = rows
                .iter()
                .skip(current * 8)
                .take(8)
                .copied()
                .collect::<Vec<_>>();
            let ids = visible.iter().map(|(s, _)| s.id.clone()).collect();
            let mut table = view()
                .test_id("skills-table")
                .mt(px(22.))
                .rounded(px(20.))
                .p_1()
                .bg(|| if dark() { rgb(0x303030) } else { rgb(0xeeeeef) })
                .child(table_head(selected, ids));
            let body = view()
                .bg(|| theme().card)
                .rounded(px(16.))
                .overflow_hidden();
            table = table.child(if visible.is_empty() {
                body.h(px(96.)).items_center().justify_center().child(
                    text(tr("No matching skills", "没有匹配的技能"))
                        .text_sm()
                        .text_color(|| theme().accent_foreground),
                )
            } else {
                body.children(
                    visible
                        .into_iter()
                        .map(|(skill, count)| row(screen, skill, count, selected, managing)),
                )
            });
            if pages > 1 {
                table = table.child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .p_2()
                        .child(action(tr("Previous", "上一页"), move || {
                            page.set(current.saturating_sub(1))
                        }))
                        .child(caption(format!("{} / {pages}", current + 1)))
                        .child(action(tr("Next", "下一页"), move || {
                            page.set((current + 1).min(pages - 1))
                        })),
                );
            }
            table
        })
    });
    view()
        .flex_1()
        .child(header(
            title,
            Some(
                text("~/.theoria/skills")
                    .text_size(px(12.))
                    .text_color(|| theme().accent_foreground)
                    .into_element(),
            ),
        ))
        .child(
            scroll().flex_1().child(
                view()
                    .p_6()
                    .child(controls)
                    .child(search)
                    .child(chips)
                    .child(table),
            ),
        )
        .child(dynamic(move || {
            (menu.get() != Menu::Closed).then(|| picker(menu, filter, page, screen))
        }))
        .child(dynamic(move || {
            managing.get().map(|id| mounts(data, managing, id))
        }))
        .into_element()
}

fn check(selected: Signal<HashSet<String>>, ids: Vec<String>) -> AnyElement {
    let keys = ids.clone();
    let active = computed(move || {
        !keys.is_empty() && selected.with(|set| keys.iter().all(|key| set.contains(key)))
    });
    button()
        .w(px(48.))
        .h_full()
        .items_center()
        .justify_center()
        .on_press(move || {
            let remove = active.get_untracked();
            selected.update(|set| {
                for id in &ids {
                    if remove {
                        set.remove(id);
                    } else {
                        set.insert(id.clone());
                    }
                }
            });
        })
        .child(
            view()
                .size(px(16.))
                .rounded_full()
                .shadow_sm()
                .bg(move || {
                    if active.get() {
                        theme().primary
                    } else {
                        theme().background
                    }
                })
                .child(when(active, || {
                    icon(Lucide::Check).text_color(|| theme().primary_foreground)
                })),
        )
        .into_element()
}

fn table_head(selected: Signal<HashSet<String>>, ids: Vec<String>) -> AnyElement {
    let title = |name| {
        text(name)
            .px_4()
            .line_height(px(16.))
            .border_l_1()
            .border_color(|| theme().border)
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(|| theme().muted_foreground)
    };
    view()
        .h(px(32.))
        .flex_row()
        .items_center()
        .child(check(selected, ids))
        .child(title(tr("Skill", "技能")).flex_1())
        .child(title(tr("Source", "来源")).w(relative(0.144)))
        .child(title(tr("Workspaces", "工作区")).w(relative(0.188)))
        .child(
            view()
                .w(px(89.))
                .h(px(16.))
                .border_l_1()
                .border_color(|| theme().border)
                .items_end()
                .pr_3()
                .child(when(
                    move || selected.with(|set| !set.is_empty()),
                    move || {
                        button()
                            .on_press(move || {
                                let keys = selected.get_untracked();
                                confirm_remove(
                            tr(
                                "Remove the selected skills and all their workspace mounts?",
                                "删除所选技能及所有工作区挂载？",
                            ),
                            move || {
                                request(
                                    move |s| async move {
                                        for id in keys {
                                            s.skills.remove(&id).await?;
                                        }
                                        Ok(())
                                    },
                                    move |result| {
                                        if let Err(e) = result {
                                            report(e);
                                        }
                                        selected.set(HashSet::new());
                                        refresh();
                                    },
                                )
                            },
                        );
                            })
                            .child(
                                labeled_icon(Lucide::Trash, tr("Delete selected", "删除已选技能"))
                                    .text_color(|| theme().destructive),
                            )
                    },
                )),
        )
        .into_element()
}

fn row(
    screen: Signal<Screen>,
    skill: &Skill,
    count: usize,
    selected: Signal<HashSet<String>>,
    managing: Signal<Option<String>>,
) -> AnyElement {
    let id = skill.id.clone();
    let edit = move || {
        let id = id.clone();
        submit(
            move |s| async move {
                let files = s.skills.read_editor_skill(&id).await?;
                Ok(Screen::Edit(Some(id), files))
            },
            move |next| screen.set(next),
        )
    };
    let id = skill.id.clone();
    let update = if skill.source_type == SkillSourceType::Git {
        let id = skill.id.clone();
        Some(
            button()
                .p_1()
                .on_press(move || {
                    let id = id.clone();
                    submit(
                        move |s| async move { s.skills.update_git_skill(&id).await },
                        move |_| refresh(),
                    )
                })
                .child(labeled_icon(Lucide::RefreshCw, tr("Update", "更新"))),
        )
    } else {
        None
    };
    view()
        .h(px(96.))
        .flex_row()
        .items_center()
        .child(check(selected, vec![id.clone()]))
        .child(
            button()
                .flex_1()
                .flex_row()
                .gap(px(14.))
                .px_4()
                .items_start()
                .on_press(edit)
                .child(icon(Lucide::Puzzle).size(px(20.)))
                .child(
                    view()
                        .flex_1()
                        .gap_1()
                        .child(
                            text(skill.folder_name.clone())
                                .text_size(px(16.))
                                .font_weight(FontWeight::MEDIUM)
                                .number_of_lines(1),
                        )
                        .child(
                            text(skill.description.clone())
                                .text_size(px(13.))
                                .number_of_lines(1)
                                .text_color(|| theme().secondary_foreground),
                        ),
                ),
        )
        .child(
            view()
                .w(relative(0.144))
                .pl_4()
                .child(caption(labels()[source(skill.source_type)])),
        )
        .child(
            view()
                .w(relative(0.188))
                .flex_row()
                .pl_4()
                .items_center()
                .child(caption(if count == 0 {
                    tr("Not mounted", "未挂载").into()
                } else {
                    format!("{count} {}", tr("mounted", "已挂载"))
                }))
                .children(update),
        )
        .child(view().w(px(89.)).pr_3().child(action(
            if count == 0 {
                tr("Mount", "挂载")
            } else {
                tr("Manage", "管理")
            },
            move || managing.set(Some(id.clone())),
        )))
        .into_element()
}

fn picker(
    menu: Signal<Menu>,
    filter: Signal<usize>,
    page: Signal<usize>,
    screen: Signal<Screen>,
) -> AnyElement {
    let mut panel = view()
        .absolute()
        .right(px(24.))
        .top(px(if menu.get_untracked() == Menu::Filter {
            192.
        } else {
            108.
        }))
        .w(px(208.))
        .p_1()
        .border_1()
        .border_color(|| theme().border)
        .bg(|| theme().card)
        .rounded_lg()
        .shadow_lg();
    let item = |label: &'static str, select: Box<dyn Fn()>| {
        button()
            .px_3()
            .py_2()
            .rounded_md()
            .hover(|s| s.bg(|| theme().muted))
            .on_press(move || {
                menu.set(Menu::Closed);
                select();
            })
            .child(text(label).text_sm())
    };
    match menu.get_untracked() {
        Menu::Add => {
            panel = panel
                .child(item(
                    tr("Create in Theoria", "在 Theoria 中创建"),
                    Box::new(move || menu.set(Menu::Create)),
                ))
                .child(item(
                    tr("Import local folder", "从本地文件夹导入"),
                    Box::new(|| {
                        spawn(async move {
                            match pick_paths(OpenDialog::folders()).await {
                                Ok(Some(paths)) => {
                                    if let Some(dir) = paths.into_iter().next() {
                                        submit(
                                            move |s| async move {
                                                s.skills.import_local_folder(dir).await
                                            },
                                            move |_| refresh(),
                                        );
                                    }
                                }
                                Ok(None) => (),
                                Err(_) => notify(
                                    tr("Could not open the folder picker.", "无法打开文件夹选择器")
                                        .into(),
                                ),
                            }
                        });
                    }),
                ))
                .child(item(
                    tr("Import from Git", "从 Git 链接导入"),
                    Box::new(move || screen.set(Screen::Git)),
                ));
        }
        Menu::Create => {
            panel = panel
                .child(item(
                    tr("Simple creation", "简单创建"),
                    Box::new(move || screen.set(Screen::New)),
                ))
                .child(item(
                    tr("Create in editor", "编辑器创建"),
                    Box::new(move || {
                        screen.set(Screen::Edit(
                            None,
                            EditorSkillFiles {
                                files: [(
                                    "SKILL.md".into(),
                                    "---\nname: \ndescription: \n---\n".into(),
                                )]
                                .into(),
                                directories: Vec::new(),
                                retained_files: Default::default(),
                            },
                        ))
                    }),
                ));
        }
        Menu::Filter => {
            for (i, label) in labels().into_iter().enumerate() {
                panel = panel.child(item(
                    label,
                    Box::new(move || {
                        filter.set(i);
                        page.set(0);
                    }),
                ));
            }
        }
        Menu::Closed => (),
    }
    view()
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        .right_0()
        .z_index(10)
        .child(view().flex_1().on_press(move || menu.set(Menu::Closed)))
        .child(panel)
        .into_element()
}

fn mounts(data: Signal<Library>, managing: Signal<Option<String>>, id: String) -> AnyElement {
    let mut panel = view()
        .w(px(440.))
        .max_w(relative(0.9))
        .max_h(relative(0.8))
        .bg(|| theme().card)
        .rounded_lg()
        .shadow_lg()
        .p_6()
        .gap_3()
        .child(
            text(tr("Manage workspaces", "管理工作区"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(18.)),
        );
    let rows = data.with(|items| {
        items
            .mounts
            .iter()
            .map(|(space, skills)| {
                let mounted = skills.contains(&id);
                let key = space.id.clone();
                let id = id.clone();
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .p_2()
                    .border_1()
                    .border_color(|| theme().border)
                    .rounded_md()
                    .child(text(space.name.clone()).text_sm())
                    .child(action(
                        if mounted {
                            tr("Unmount", "卸载")
                        } else {
                            tr("Mount", "挂载")
                        },
                        move || {
                            let (key, id) = (key.clone(), id.clone());
                            submit(
                                move |s| async move {
                                    if mounted {
                                        s.skills.unmount_from_workspace(&key, &id).await
                                    } else {
                                        s.skills.mount_to_workspace(&key, &id).await.map(drop)
                                    }
                                },
                                move |()| refresh(),
                            );
                        },
                    ))
            })
            .collect::<Vec<_>>()
    });
    if rows.is_empty() {
        panel = panel.child(caption(tr("Create a workspace first.", "请先创建工作区")));
    } else {
        panel = panel.child(
            scroll()
                .max_h(px(320.))
                .child(view().gap_2().children(rows)),
        );
    }
    view()
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        .right_0()
        .bg(rgba(0x00000044))
        .items_center()
        .justify_center()
        .z_index(10)
        .child(panel.child(action(tr("Done", "完成"), move || managing.set(None))))
        .into_element()
}

fn git_import(screen: Signal<Screen>) -> AnyElement {
    let url = signal(String::new());
    let busy = signal(false);
    view()
        .gap_4()
        .p_6()
        .child(heading(tr("Import from Git", "从 Git 链接导入")))
        .child(field(tr("Git repository URL", "Git 仓库地址"), url))
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(action(tr("Cancel", "取消"), move || {
                    screen.set(Screen::List)
                }))
                .child(primary(tr("Import", "导入"), move || {
                    if busy.get_untracked() {
                        return;
                    }
                    busy.set(true);
                    let source = url.get_untracked();
                    request(
                        move |s| async move { s.skills.import_git_repository(source).await },
                        move |result| {
                            busy.set(false);
                            match result {
                                Ok(_) => screen.set(Screen::List),
                                Err(e) => report(e),
                            }
                        },
                    );
                })),
        )
        .into_element()
}

fn entry(id: &'static str, label: &'static str, value: Signal<String>, height: f32) -> AnyElement {
    view()
        .gap_1()
        .child(text(label).text_sm().font_weight(FontWeight::MEDIUM))
        .child(
            input()
                .test_id(id)
                .multiline(height > 40.)
                .submit_behavior(SubmitBehavior::Newline)
                .value(move || value.get())
                .on_change(move |v: &str| value.set(v.to_owned()))
                .h(px(height))
                .px_3()
                .py_2()
                .text_sm()
                .text_color(|| theme().foreground)
                .border_1()
                .border_color(|| theme().border)
                .rounded(px(8.))
                .shadow_sm()
                .bg(|| theme().background),
        )
        .into_element()
}

fn editor(
    screen: Signal<Screen>,
    existing: Option<(Option<String>, EditorSkillFiles)>,
) -> AnyElement {
    let name = signal(String::new());
    let description = signal(String::new());
    let body = signal(String::new());
    let busy = signal(false);
    let simple = existing.is_none();
    let title = if simple {
        tr("Create skill", "创建技能")
    } else {
        tr("Edit skill", "编辑技能")
    };
    let cancel = move || screen.set(Screen::List);
    let mut panel = view()
        .gap_4()
        .border_1()
        .border_color(|| theme().border)
        .rounded(px(12.))
        .p_6()
        .bg(|| theme().card);
    let path = signal("SKILL.md".to_owned());
    let mut tabs = view().flex_row().flex_wrap().gap_2();
    if let Some((_, draft)) = &existing {
        if let Some(manifest) = draft.files.get("SKILL.md") {
            body.set(manifest.clone());
        } else {
            return view()
                .gap_2()
                .p_6()
                .child(caption(tr(
                    "This skill has no editable SKILL.md.",
                    "此技能没有可编辑的 SKILL.md。",
                )))
                .child(action(tr("Back", "返回"), cancel))
                .into_element();
        }
    } else {
        panel = panel
            .child(entry("skill-name", tr("Skill name", "技能名称"), name, 38.))
            .child(entry(
                "skill-description",
                tr("Description", "描述"),
                description,
                96.,
            ));
    }
    let draft = stored(existing);
    if !simple {
        let files = draft.with(|v| {
            v.as_ref()
                .map(|(_, editor)| editor.files.keys().cloned().collect::<Vec<_>>())
                .unwrap_or_default()
        });
        for key in files {
            tabs = tabs.child(action(key.clone(), move || {
                draft.with(|v| {
                    if let Some((_, editor)) = v {
                        editor
                            .files
                            .insert(path.get_untracked(), body.get_untracked());
                        body.set(editor.files[&key].clone());
                        path.set(key.clone());
                    }
                })
            }));
        }
        panel = panel.child(tabs);
    }
    let save = move || {
        if busy.get_untracked() {
            return;
        }
        let draft = draft.get();
        let (title, desc, content, file) = (
            name.get_untracked(),
            description.get_untracked(),
            body.get_untracked(),
            path.get_untracked(),
        );
        busy.set(true);
        request(
            move |s| async move {
                if let Some((id, mut files)) = draft {
                    files.files.insert(file, content);
                    if let Some(id) = id {
                        s.skills
                            .save_editor_skill(
                                files.files,
                                files.directories,
                                Some(&id),
                                files.retained_files,
                            )
                            .await
                    } else {
                        s.skills
                            .create_editor_skill(files.files, files.directories)
                            .await
                    }
                } else {
                    s.skills.create_platform_skill(title, desc, content).await
                }
            },
            move |result| {
                busy.set(false);
                match result {
                    Ok(_) => screen.set(Screen::List),
                    Err(e) => report(e),
                }
            },
        );
    };
    panel = panel
        .child(entry(
            "skill-content",
            tr("Main content", "主要内容"),
            body,
            288.,
        ))
        .child(
            view()
                .flex_row()
                .justify_end()
                .gap_2()
                .child(action(tr("Cancel", "取消"), cancel))
                .child(primary(
                    if simple { title } else { tr("Save", "保存") },
                    save,
                )),
        );
    let path = if simple {
        "/simple-create-skill"
    } else {
        "/skills/edit-skill"
    };
    let location = text(path)
        .text_size(px(12.))
        .text_color(|| theme().accent_foreground);
    let description = if simple {
        tr(
            "Enter the minimum required content and Theoria will generate and manage SKILL.md.",
            "输入必要信息，Theoria 将生成并管理 SKILL.md。",
        )
    } else {
        tr(
            "Edit the managed copy of your skill.",
            "编辑托管的技能副本。",
        )
    };
    let back = button().self_start().py_1().on_press(cancel).child(
        text(tr("Back to Skill Library", "返回技能库"))
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(|| theme().secondary_foreground),
    );
    let form = view()
        .w(relative(1.))
        .max_w(px(760.))
        .self_center()
        .child(back)
        .child(
            view().mt_3().gap_2().mb_6().child(heading(title)).child(
                text(description)
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .text_color(|| theme().secondary_foreground),
            ),
        )
        .child(panel);
    view()
        .flex_1()
        .child(header(title, Some(location.into_element())))
        .child(scroll().flex_1().child(view().p_6().child(form)))
        .into_element()
}
