//! Database-backed benchmark catalog and filters.
use super::{popup, Screen};
use crate::desktop::{
    action, caption, header, heading, refresh, request, revision, submit, tr, workspace,
};
use crate::domain::benchmark::{BenchmarkSummary, BenchmarkTag};
use nsh_base::{button, input, theme};
use nsh_core::prelude::*;
use nsh_icon::{icon, Icon};
use nsh_icon_lucide::Lucide;

fn pill(glyph: Icon, label: impl Into<String>) -> AnyElement {
    button()
        .min_w(px(100.))
        .h(px(32.))
        .px(px(10.))
        .flex_row()
        .gap(px(6.))
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(|| theme().border)
        .bg(|| theme().background)
        .hover(|s| s.bg(|| theme().muted))
        .child(icon(glyph))
        .child(text(label.into()).text_sm().font_weight(FontWeight::MEDIUM))
        .into_element()
}

fn choose(label: &'static str, active: bool, select: impl Fn() + 'static) -> AnyElement {
    button()
        .flex_row()
        .gap(px(10.))
        .h(px(36.))
        .px(px(10.))
        .rounded_md()
        .items_center()
        .hover(|s| s.bg(|| theme().muted))
        .on_press(select)
        .child(icon(Lucide::Check).opacity(if active { 1. } else { 0. }))
        .child(text(label).text_sm())
        .into_element()
}

fn add_menu(screen: Signal<Screen>) -> AnyElement {
    let open = signal(false);
    let trigger = button()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .w(px(107.))
        .h(px(36.))
        .rounded(px(8.))
        .bg(rgb(0x171717))
        .text_color(rgb(0xffffff))
        .dark(|s| s.bg(rgb(0xf5f5f5)).text_color(rgb(0x171717)))
        .hover(|s| s.opacity(0.9))
        .child(icon(Lucide::Plus))
        .child(
            text(tr("Add new", "新建"))
                .text_sm()
                .font_weight(FontWeight::MEDIUM),
        );
    let items = [
        (tr("New benchmark", "新建 Benchmark"), Screen::Editor(None)),
        (tr("Import folder", "导入文件夹"), Screen::Import),
        (tr("Add public benchmark", "添加公开评测"), Screen::Public),
        (tr("Drafts", "草稿"), Screen::Drafts),
    ];
    popup(
        open,
        trigger.into_element(),
        220.,
        view()
            .children(items.into_iter().map(move |(label, target)| {
                button()
                    .h(px(36.))
                    .justify_center()
                    .px_3()
                    .rounded_md()
                    .hover(|s| s.bg(|| theme().muted))
                    .on_press(move || screen.set(target.clone()))
                    .child(text(label).text_sm())
            }))
            .into_element(),
    )
}

fn filter_tags(tags: Signal<Vec<BenchmarkTag>>, selected: Signal<Vec<String>>) -> AnyElement {
    let open = signal(false);
    let query = signal(String::new());
    let label = tr("Tags", "标签");
    let trigger = button()
        .min_w(px(100.))
        .h(px(32.))
        .px(px(10.))
        .flex_row()
        .gap(px(6.))
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(|| theme().border)
        .bg(|| theme().background)
        .hover(|s| s.bg(|| theme().muted))
        .child(icon(Lucide::Tag))
        .child(
            text(move || {
                let count = selected.with(Vec::len);
                if count == 0 {
                    label.to_owned()
                } else {
                    format!("{label} ({count})")
                }
            })
            .text_sm()
            .font_weight(FontWeight::MEDIUM),
        );
    let body = view()
        .gap_2()
        .child(crate::desktop::field(
            tr("Search tags…", "搜索标签…"),
            query,
        ))
        .child(scroll().max_h(px(320.)).child(dynamic(move || {
            let q = query.get().to_lowercase();
            let colors = [0x3b82f6, 0x8b5cf6, 0x10b981, 0xef4444, 0xf59e0b, 0x06b6d4];
            tags.get()
                .into_iter()
                .enumerate()
                .filter(|(_, tag)| tag.name.to_lowercase().contains(&q))
                .map(|(i, tag)| {
                    let id = tag.id.clone();
                    button()
                        .h(px(36.))
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .px(px(10.))
                        .rounded_md()
                        .hover(|s| s.bg(|| theme().muted))
                        .on_press(move || {
                            selected.update(|ids| {
                                if ids.contains(&tag.id) {
                                    ids.retain(|item| item != &tag.id);
                                } else {
                                    ids.push(tag.id.clone());
                                }
                            })
                        })
                        .child(icon(Lucide::Check).opacity(move || {
                            if selected.with(|ids| ids.contains(&id)) {
                                1.0_f32
                            } else {
                                0.0_f32
                            }
                        }))
                        .child(
                            view()
                                .size(px(10.))
                                .rounded_full()
                                .bg(rgb(colors[i % colors.len()])),
                        )
                        .child(text(tag.name).text_sm())
                })
                .collect::<Vec<_>>()
        })));
    popup(open, trigger.into_element(), 360., body.into_element())
}

fn summary(
    row: BenchmarkSummary,
    tag: Option<&BenchmarkTag>,
    screen: Signal<Screen>,
) -> AnyElement {
    let mut head = view()
        .flex_row()
        .items_center()
        .justify_between()
        .child(icon(Lucide::ListChecks).size(px(20.)));
    if let Some(tag) = tag {
        head = head.child(
            view()
                .flex_row()
                .gap(px(6.))
                .items_center()
                .px(px(10.))
                .py(px(7.))
                .rounded_full()
                .border_1()
                .border_color(|| theme().border)
                .child(icon(super::editor::tag_icon(&tag.icon)))
                .child(text(tag.name.clone()).text_xs()),
        );
    }
    let id = row.id.clone();
    view()
        .flex_1()
        .min_w(px(0.))
        .gap_4()
        .p_6()
        .rounded(px(12.))
        .border_1()
        .border_color(|| theme().border)
        .child(
            button()
                .gap_4()
                .on_press(move || {
                    let id = id.clone();
                    submit(
                        move |s| async move { s.benchmarks.detail(&id, None).await },
                        move |detail| screen.set(Screen::Overview(Box::new(detail))),
                    );
                })
                .child(head)
                .child(
                    text(row.name.clone())
                        .text_size(px(18.))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    text(row.description.clone())
                        .text_sm()
                        .h(px(40.))
                        .overflow_hidden()
                        .text_color(rgb(0x525252))
                        .dark(|s| s.text_color(rgb(0xd4d4d4))),
                )
                .child(
                    text(format!(
                        "{} {} · {}",
                        row.case_count,
                        tr("cases", "个 Case"),
                        tr("Automatic checks", "自动校验")
                    ))
                    .text_xs(),
                ),
        )
        .child(
            button()
                .self_start()
                .h(px(36.))
                .min_w(px(112.))
                .flex_row()
                .items_center()
                .justify_center()
                .gap_2()
                .rounded(px(8.))
                .border_1()
                .border_color(|| theme().border)
                .on_press(move || screen.set(Screen::Mount(Box::new(row.clone()))))
                .child(icon(Lucide::Plus))
                .child(text(tr("Mount", "挂载")).text_sm()),
        )
        .into_element()
}

pub(super) fn catalog(screen: Signal<Screen>) -> AnyElement {
    let tags = signal(Vec::new());
    submit(
        |s| async move { s.benchmarks.tags().await },
        move |rows| tags.set(rows),
    );
    let selected = signal(Vec::<String>::new());
    let search = signal(String::new());
    let order = signal(0usize);
    let author = signal(0usize);
    let sort_by = [
        ("newest", tr("Newest", "最新创建")),
        ("updated", tr("Recently updated", "最近更新")),
        ("oldest", tr("Oldest", "最早创建")),
        ("alphabetical", tr("Alphabetical", "名称排序")),
    ];
    let authors = [
        (None, tr("All authors", "全部作者")),
        (Some("platform"), tr("Platform", "平台")),
        (Some("myself"), tr("MySelf", "本人")),
    ];
    let filters = view()
        .flex_row()
        .items_center()
        .flex_wrap()
        .gap_2()
        .child(dynamic(move || {
            let all =
                selected.with(Vec::is_empty) && author.get() == 0 && search.with(String::is_empty);
            button()
                .h(px(32.))
                .min_w(px(126.))
                .px(px(11.))
                .rounded_full()
                .border_1()
                .items_center()
                .justify_center()
                .bg(move || {
                    if all {
                        theme().foreground
                    } else {
                        theme().background
                    }
                })
                .border_color(move || {
                    if all {
                        theme().foreground
                    } else {
                        theme().border
                    }
                })
                .on_press(move || {
                    batch(|| {
                        selected.set(Vec::new());
                        author.set(0);
                        order.set(0);
                        search.set(String::new());
                    })
                })
                .child(
                    text(tr("All benchmarks", "全部 Benchmark"))
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || {
                            if all {
                                theme().background
                            } else {
                                theme().foreground
                            }
                        }),
                )
        }))
        .child(filter_tags(tags, selected))
        .child(dynamic(move || {
            let current = order.get();
            let open = signal(false);
            popup(
                open,
                pill(Lucide::ArrowDownUp, sort_by[current].1),
                220.,
                view()
                    .gap_1()
                    .child(caption(tr("Sort by", "排序方式")))
                    .children(sort_by.into_iter().enumerate().map(|(i, (_, label))| {
                        choose(label, current == i, move || {
                            open.set(false);
                            order.set(i);
                        })
                    }))
                    .into_element(),
            )
        }))
        .child(dynamic(move || {
            let current = author.get();
            let open = signal(false);
            popup(
                open,
                pill(
                    Lucide::UserSearch,
                    if current == 0 {
                        tr("Author", "作者")
                    } else {
                        authors[current].1
                    },
                ),
                240.,
                view()
                    .gap_1()
                    .child(caption(tr("Filter by author", "按作者筛选")))
                    .children(authors.into_iter().enumerate().map(|(i, (_, label))| {
                        choose(label, current == i, move || {
                            open.set(false);
                            author.set(i);
                        })
                    }))
                    .into_element(),
            )
        }));
    let results = dynamic(move || {
        revision().get();
        let query = search.get();
        let ids = selected.get();
        let by = authors[author.get()].0;
        let sort = sort_by[order.get()].0;
        let rows = signal(Vec::<BenchmarkSummary>::new());
        let next = signal(0u32);
        let pending = signal(false);
        let failed = signal(false);
        let more = signal(true);
        let owner = Owner::current();
        let load = move || {
            if pending.get_untracked() {
                return;
            }
            failed.set(false);
            pending.set(true);
            let query = query.clone();
            let ids = ids.clone();
            let index = next.get_untracked();
            owner.run(|| {
                request(
                    move |s| async move { s.benchmarks.list(&query, &ids, by, sort, index).await },
                    move |result| {
                        pending.set(false);
                        match result {
                            Ok(items) => {
                                more.set(items.len() == 30);
                                next.set(index + 1);
                                rows.update(|all| all.extend(items));
                            }
                            Err(_) => failed.set(true),
                        }
                    },
                )
            });
        };
        load();
        dynamic(move || {
            let load = load.clone();
            let items = rows.get();
            if failed.get() {
                return view()
                    .gap_3()
                    .child(caption(tr(
                        "Could not load benchmarks. Please try again.",
                        "无法加载 Benchmark，请重试。",
                    )))
                    .child(action(tr("Retry", "重试"), load))
                    .into_element();
            }
            if items.is_empty() {
                return view()
                    .p_6()
                    .items_center()
                    .child(caption(if pending.get() {
                        tr("Loading…", "加载中…")
                    } else {
                        tr(
                            "No benchmarks found. Create one or clear the filters.",
                            "没有匹配的 Benchmark。可以新建或清除筛选条件。",
                        )
                    }))
                    .into_element();
            }
            let columns = if window().width.0 >= 1024. { 2 } else { 1 };
            let mut list = view().gap_4();
            let tags = tags.get();
            for chunk in items.chunks(columns) {
                let mut row = view().flex_row().gap_4();
                for item in chunk {
                    row = row.child(summary(
                        item.clone(),
                        tags.iter().find(|tag| tag.id == item.tag_id),
                        screen,
                    ));
                }
                if chunk.len() < columns {
                    row = row.child(view().flex_1());
                }
                list = list.child(row);
            }
            if more.get() {
                list = list.child(action(tr("Load more", "加载更多"), load));
            }
            list.into_element()
        })
    });
    let title = view()
        .gap(px(6.))
        .child(
            view()
                .h(px(41.))
                .justify_center()
                .child(heading("Benchmarks")),
        )
        .child(
            text(tr(
                "Choose a benchmark. Mount it to a Workspace. Compare your Agents.",
                "选择一套评测题，挂载到工作区，对比你的 Agent。",
            ))
            .text_size(px(15.))
            .line_height(px(22.))
            .text_color(|| theme().secondary_foreground),
        );
    let toolbar = view()
        .flex_row()
        .flex_wrap()
        .justify_between()
        .items_center()
        .gap_4()
        .child(title)
        .child(add_menu(screen));
    let search_box = view()
        .h(px(40.))
        .max_w(px(640.))
        .border_1()
        .border_color(|| theme().border)
        .rounded(px(8.))
        .px_3()
        .flex_row()
        .items_center()
        .gap_2()
        .child(icon(Lucide::Search).text_color(|| theme().muted_foreground))
        .child(
            input()
                .flex_1()
                .text_size(px(14.))
                .text_color(|| theme().foreground)
                .placeholder(tr("Search benchmarks", "搜索 Benchmark"))
                .value(move || search.get())
                .on_change(move |value: &str| search.set(value.to_owned())),
        );
    let body = view()
        .px(px(40.))
        .py(px(30.))
        .gap(px(24.))
        .child(toolbar)
        .child(search_box)
        .child(filters)
        .child(results);
    view()
        .flex_1()
        .child(header("Benchmarks", None))
        .child(scroll().flex_1().child(body))
        .into_element()
}

pub(super) fn mount(summary: BenchmarkSummary) -> AnyElement {
    let choices = signal(None);
    submit(
        |s| async move { s.workspaces.list().await },
        move |rows| choices.set(Some(rows)),
    );
    view()
        .gap_4()
        .child(heading(format!("{} {}", tr("Mount", "挂载"), summary.name)))
        .child(caption(tr("Choose a workspace", "选择工作区")))
        .child(dynamic(move || {
            let Some(rows) = choices.get() else {
                return caption(tr("Loading…", "加载中…"));
            };
            if rows.is_empty() {
                return caption(tr(
                    "Create a workspace from the sidebar first.",
                    "请先在侧边栏创建工作区。",
                ));
            }
            let mut list = view().test_id("mount-targets").gap_2();
            for item in rows {
                let id = summary.id.clone();
                let version = summary.version_id.clone();
                list = list.child(action(item.name, move || {
                    let (ws, id, version) = (item.id.clone(), id.clone(), version.clone());
                    submit(
                        move |s| async move { s.benchmarks.mount(ws, id, version).await },
                        move |mount| {
                            refresh();
                            batch(|| {
                                workspace().set(Some(mount.workspace_id.clone()));
                                super::open_mount(mount);
                            });
                        },
                    );
                }));
            }
            list.into_element()
        }))
        .into_element()
}
