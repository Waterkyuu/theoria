use super::super::{caption, field, header, notify, report, request, tr, work::product};
use super::{dialog_frame, LINE, MUTE, SOFT};
use crate::adapters::activity::SystemAgentActivityAdapter;
use crate::adapters::process::SystemAgentProcessAdapter;
use crate::domain::agent_activity::{AgentActivity, AgentActivityStatus as Status};
use crate::domain::agent_kind::AgentKind;
use crate::error::AppError;
use crate::services::activity::SystemAgentActivityMonitor;
use crate::services::process::AgentProcessMonitor;
use nsh_base::{button, theme};
use nsh_core::{prelude::*, storage::Storage};
use nsh_icon::{icon, labeled_icon};
use nsh_icon_lucide::Lucide;
use std::time::Duration;
use tokio::sync::watch;

fn matches_activity(item: &AgentActivity, query: &str, selected: Option<Status>) -> bool {
    selected.is_none_or(|status| status == item.status)
        && (query.is_empty()
            || product(item.agent).to_lowercase().contains(query)
            || item
                .title
                .as_deref()
                .is_some_and(|title| title.to_lowercase().contains(query)))
}

/// Keep only the latest snapshot. Navigating away drops the sole receiver,
/// releasing both OS monitors on a worker thread.
async fn observe(tx: watch::Sender<Vec<AgentActivity>>) -> Result<(), AppError> {
    let updates = tx.clone();
    let monitors = tokio::task::spawn_blocking(move || {
        let changed = updates.clone();
        let activity = SystemAgentActivityMonitor::start(
            SystemAgentActivityAdapter::default(),
            Default::default(),
            move |snapshot| {
                changed.send_replace(snapshot);
            },
        )
        .map_err(|_| AppError::ProcessProbeFailed)?;
        let handle = activity.handle();
        let process = AgentProcessMonitor::start(
            SystemAgentProcessAdapter::default(),
            Duration::from_secs(1),
            move |states| handle.update_process_states(states),
        )?;
        activity
            .handle()
            .update_process_states(process.current_states()?);
        updates.send_modify(|items| *items = activity.current_activities());
        Ok::<_, AppError>((process, activity))
    })
    .await
    .map_err(|_| AppError::WorkerFailed)??;
    tx.closed().await;
    tokio::task::spawn_blocking(move || drop(monitors))
        .await
        .map_err(|_| AppError::WorkerFailed)
}

const LANES: [(Status, &str); 4] = [
    (Status::Running, "Running"),
    (Status::Waiting, "Waiting"),
    (Status::Finish, "Finished"),
    (Status::Error, "Failed"),
];

const ORDER: &str = "theoria.board.columns";

fn order_from_labels(saved: &str) -> [usize; 4] {
    let mut order = [0, 1, 2, 3];
    order.sort_by_key(|&i| {
        saved
            .split(',')
            .position(|label| label == LANES[i].1)
            .unwrap_or(usize::MAX)
    });
    order
}

fn move_column(order: Signal<[usize; 4]>, index: usize, offset: isize) {
    let mut next = order.get_untracked();
    let to = index.saturating_add_signed(offset).min(next.len() - 1);
    match to.cmp(&index) {
        std::cmp::Ordering::Less => next[to..=index].rotate_right(1),
        std::cmp::Ordering::Greater => next[index..=to].rotate_left(1),
        std::cmp::Ordering::Equal => return,
    }
    if Storage::set_item(ORDER, next.map(|i| LANES[i].1).join(",")).is_err() {
        notify(tr("Could not save the board layout.", "无法保存看板布局。").into());
    }
    order.set(next);
}

pub(in crate::desktop) fn board() -> AnyElement {
    let activities = signal(None::<Vec<AgentActivity>>);
    let search = signal(String::new());
    let selected = signal(None::<Status>);
    let failed = signal(false);
    let order = signal(order_from_labels(
        &Storage::get_item(ORDER).unwrap_or_default(),
    ));
    let (tx, mut rx) = watch::channel(Vec::new());
    request(
        move |_| observe(tx),
        move |result| {
            if let Err(error) = result {
                failed.set(true);
                report(error);
            }
        },
    );
    spawn(async move {
        while rx.changed().await.is_ok() {
            activities.set(Some(rx.borrow_and_update().clone()));
        }
    });
    let searching = signal(false);
    let outer = element_ref();
    let lists = LANES.map(|_| element_ref());
    let search_button = button()
        .p_1()
        .on_press(move || searching.set(true))
        .child(labeled_icon(Lucide::Search, tr("Search tasks", "搜索任务")));
    let grid =
        dynamic(move || {
            if failed.get() {
                return caption(tr("Activity monitor unavailable.", "无法读取 Agent 活动。"));
            }
            let items = activities.get().unwrap_or_default();
            let (columns, height) = geometry();
            let indices = order.get();
            view()
                .gap_4()
                .children(indices.chunks(columns).enumerate().map(|(row, indices)| {
                    view().flex_row().h(px(height)).gap_4().children(
                        indices.iter().enumerate().map(|(col, &key)| {
                            let status = LANES[key].0;
                            let lane = items
                                .iter()
                                .filter(|item| item.status == status)
                                .collect::<Vec<_>>();
                            column(order, row * columns + col, status, lane, lists[key])
                        }),
                    )
                }))
                .into_element()
        });
    view()
        .flex_1()
        .child(header(
            tr("Agent run board", "Agent 运行看板"),
            Some(search_button.into_element()),
        ))
        .child(
            scroll()
                .element_ref(&outer)
                .flex_1()
                .child(view().p_6().child(grid)),
        )
        .child(when(
            move || searching.get(),
            move || {
                let results = dynamic(move || {
                    let query = search.get().trim().to_lowercase();
                    let filter = selected.get();
                    let items = activities.get().unwrap_or_default();
                    let mut rows = Vec::new();
                    for (slot, key) in order.get().into_iter().enumerate() {
                        let status = LANES[key].0;
                        for (index, item) in items
                            .iter()
                            .filter(|item| item.status == status)
                            .enumerate()
                        {
                            if !matches_activity(item, &query, filter) {
                                continue;
                            }
                            rows.push(
                                button()
                                    .flex_row()
                                    .items_center()
                                    .gap_3()
                                    .p_2()
                                    .rounded_md()
                                    .hover(|s| s.bg(SOFT))
                                    .on_press(move || {
                                        let (count, height) = geometry();
                                        outer.scroll_to(
                                            point(
                                                px(0.),
                                                px((slot / count) as f32 * (height + 16.)),
                                            ),
                                            true,
                                        );
                                        lists[key].scroll_to(
                                            point(px(0.), px(index as f32 * 204.)),
                                            true,
                                        );
                                        searching.set(false);
                                    })
                                    .child(icon(Lucide::Bot))
                                    .child(
                                        text(item.title.clone().unwrap_or_else(|| {
                                            tr("Untitled task", "未命名任务").into()
                                        }))
                                        .text_sm()
                                        .number_of_lines(1)
                                        .flex_1(),
                                    )
                                    .child(caption(format!(
                                        "{} · {}",
                                        product(item.agent),
                                        label(status)
                                    )))
                                    .into_element(),
                            );
                        }
                    }
                    if rows.is_empty() {
                        rows.push(caption(tr("No matching tasks", "没有找到匹配的任务")));
                    }
                    rows
                });
                let statuses =
                    view()
                        .flex_row()
                        .gap_2()
                        .flex_wrap()
                        .children(LANES.map(|(state, _)| {
                            button()
                                .on_press(move || {
                                    selected.update(|current| {
                                        *current = (*current != Some(state)).then_some(state)
                                    })
                                })
                                .rounded_md()
                                .p_1()
                                .style_when(move || selected.get() == Some(state), |s| s.bg(LINE))
                                .child(text(label(state)).text_size(px(12.)))
                        }));
                dialog_frame(
                    move || searching.set(false),
                    view()
                        .gap_3()
                        .child(
                            text(tr("Search tasks", "搜索任务"))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(20.)),
                        )
                        .child(field(
                            tr("Search tasks or agents", "搜索任务或 Agent"),
                            search,
                        ))
                        .child(statuses)
                        .child(scroll().max_h(px(320.)).child(view().child(results)))
                        .into_element(),
                )
            },
        ))
        .into_element()
}

fn geometry() -> (usize, f32) {
    let size = window();
    let columns = if size.width.0 >= 1280. {
        4
    } else if size.width.0 >= 1024. {
        2
    } else {
        1
    };
    (columns, (size.height.0 - 92.).max(512.))
}

fn label(status: Status) -> &'static str {
    match status {
        Status::Running => tr("Running", "运行中"),
        Status::Waiting => tr("Awaiting user", "等待用户"),
        Status::Finish => tr("Finish", "已完成"),
        Status::Error => tr("Error", "异常"),
    }
}

fn column(
    order: Signal<[usize; 4]>,
    index: usize,
    status: Status,
    lane: Vec<&AgentActivity>,
    list: ElementRef,
) -> AnyElement {
    let x = animated_value(0.);
    let y = animated_value(0.);
    let width = signal(0.);
    let handle = view()
        .focusable(true)
        .p_1()
        .label(format!("{} {}", tr("Drag", "拖动"), label(status)))
        .pan_values(Some(&x), Some(&y))
        .on_pan_end(move |event: &PanEvent| {
            x.set(0.);
            y.set(0.);
            if event.cancelled {
                return;
            }
            let (columns, height) = geometry();
            let dx = (event.translation.x.0 / (width.get_untracked() + 16.)).round() as isize;
            let dy = (event.translation.y.0 / (height + 16.)).round() as isize;
            let col = (index % columns).saturating_add_signed(dx).min(columns - 1);
            let row = (index / columns)
                .saturating_add_signed(dy)
                .min(4 / columns - 1);
            move_column(
                order,
                index,
                (row * columns + col) as isize - index as isize,
            );
        })
        .on_key_down(move |event: &KeyEvent| match event.key.as_str() {
            "ArrowLeft" | "ArrowUp" => move_column(order, index, -1),
            "ArrowRight" | "ArrowDown" => move_column(order, index, 1),
            _ => (),
        })
        .child(icon(Lucide::GripVertical).text_color(MUTE));
    let dot = match status {
        Status::Running => 0x155dfc,
        Status::Waiting => 0xffb91f,
        Status::Finish => 0x20b26b,
        Status::Error => 0xe5484d,
    };
    view()
        .flex_1()
        .rounded(px(16.))
        .bg(SOFT)
        .p_2()
        .bind_translate_x(&x)
        .bind_translate_y(&y)
        .on_layout(move |bounds: &Bounds<Points>| width.set(bounds.size.width.0))
        .child(
            view()
                .flex_row()
                .px_2()
                .py(px(10.))
                .items_center()
                .gap_2()
                .child(handle)
                .child(view().size(px(10.)).rounded(px(5.)).bg(rgb(dot)))
                .child(
                    text(label(status))
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(
                    text(lane.len().to_string())
                        .text_size(px(14.))
                        .text_color(MUTE),
                ),
        )
        .child(
            scroll().element_ref(&list).flex_1().child(
                view()
                    .p_1()
                    .gap_3()
                    .children(lane.is_empty().then(|| {
                        text(tr("No tasks in this status", "此状态下暂无任务"))
                            .text_size(px(12.))
                            .text_color(|| theme().muted_foreground)
                            .text_center()
                            .py(px(40.))
                    }))
                    .children(lane.into_iter().map(card)),
            ),
        )
        .into_element()
}

fn card(item: &AgentActivity) -> AnyElement {
    let time = i64::try_from(item.updated_at_ms)
        .ok()
        .and_then(chrono::DateTime::from_timestamp_millis);
    let description = match item.status {
        Status::Running => tr("In progress", "正在执行"),
        Status::Waiting => tr("Needs an answer to continue", "需要回答后继续"),
        Status::Finish => tr("Successful", "已完成"),
        Status::Error => tr("Needs attention", "需要处理"),
    };
    view()
        .w_full()
        .max_w(px(288.))
        .h(px(192.))
        .p_3()
        .rounded(px(12.))
        .border_1()
        .border_color(LINE)
        .bg(|| theme().background)
        .gap_3()
        .child(
            view()
                .flex_row()
                .gap_1()
                .items_center()
                .child(
                    text(description)
                        .text_size(px(12.))
                        .number_of_lines(1)
                        .flex_1(),
                )
                .child(icon(Lucide::Bot).size(px(14.)))
                .child(
                    text(product(item.agent))
                        .text_size(px(12.))
                        .text_color(MUTE),
                ),
        )
        .child(
            text(
                item.title
                    .clone()
                    .unwrap_or_else(|| tr("Untitled task", "未命名任务").into()),
            )
            .text_size(px(14.))
            .font_weight(FontWeight::MEDIUM)
            .number_of_lines(2),
        )
        .children(
            item.context_usage
                .filter(|usage| usage.window_tokens > 0 && item.agent != AgentKind::WorkBuddy)
                .map(|usage| {
                    let value =
                        (100. * usage.used_tokens as f32 / usage.window_tokens as f32).min(100.);
                    view()
                        .gap_1()
                        .child(
                            view()
                                .flex_row()
                                .justify_between()
                                .child(
                                    text(tr("Context usage", "上下文占用"))
                                        .text_size(px(12.))
                                        .text_color(MUTE),
                                )
                                .child(
                                    text(format!("{value:.0}%"))
                                        .text_size(px(12.))
                                        .text_color(MUTE),
                                ),
                        )
                        .child(
                            view().h(px(4.)).rounded(px(2.)).bg(LINE).child(
                                view()
                                    .h_full()
                                    .rounded(px(2.))
                                    .w(percentage(value / 100.0))
                                    .bg(rgb(if value >= 80. { 0xf97316 } else { 0x155dfc })),
                            ),
                        )
                }),
        )
        .child(view().flex_1())
        .children(time.map(|at| {
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .border_t_1()
                .border_color(LINE)
                .pt_2()
                .child(
                    text(at.format("%H:%M UTC").to_string())
                        .text_size(px(12.))
                        .text_color(MUTE)
                        .flex_1(),
                )
                .child(icon(Lucide::Clock).size(px(14.)).text_color(MUTE))
                .child(
                    text(at.format("%m/%d").to_string())
                        .text_size(px(12.))
                        .text_color(MUTE),
                )
        }))
        .into_element()
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_search_combines_lifecycle_with_agent_name_or_title() {
        let mut activity = AgentActivity {
            id: "sample".into(),
            title: None,
            agent: AgentKind::Claude,
            status: Status::Waiting,
            updated_at_ms: 100,
            context_usage: None,
        };
        assert!(matches_activity(
            &activity,
            "claude code",
            Some(Status::Waiting)
        ));
        assert!(!matches_activity(
            &activity,
            "claude",
            Some(Status::Running)
        ));
        activity.title = Some("Fix Build".into());
        assert!(matches_activity(&activity, "build", None));
        assert!(!matches_activity(&activity, "other", None));
    }
    #[test]
    fn restores_only_one_column_per_status_even_when_preferences_are_corrupt() {
        assert_eq!(
            order_from_labels("Waiting,Failed,Finished,Running"),
            [1, 3, 2, 0]
        );
        assert_eq!(order_from_labels("Failed,Failed"), [3, 0, 1, 2]);
    }
}
