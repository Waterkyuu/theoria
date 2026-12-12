//! Appearance and language use the same choices as the original settings page.
use super::{header, heading, notify, tr};
use nsh_base::{button, theme};
use nsh_core::{
    element::desktop::{popup_menu, MenuItem},
    prelude::*,
    storage::Storage,
};
use nsh_icon::icon;
use nsh_icon_lucide::Lucide;

const APPEARANCE: &str = "theoria.appearance";
const LANGUAGE: &str = "theoria.language";

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Language {
    #[default]
    English,
    Chinese,
}

fn apply_language(tag: &str) {
    crate::i18n::set_locale(tag);
    global::<Language>().set(if tag.starts_with("zh") {
        Language::Chinese
    } else {
        Language::English
    });
}

pub(super) fn load() {
    let mode = match Storage::get_item(APPEARANCE).as_deref() {
        Some("Light") => Appearance::Light,
        Some("Dark") => Appearance::Dark,
        _ => Appearance::System,
    };
    set_color_scheme(mode);
    global::<Appearance>().set(mode);
    apply_language(
        Storage::get_item(LANGUAGE)
            .as_deref()
            .unwrap_or(locale().as_str()),
    );
}

fn preference(
    title: &'static str,
    description: &'static str,
    label: &'static str,
    items: Vec<MenuItem>,
) -> AnyElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .p_6()
        .child(
            view()
                .flex_1()
                .max_w(px(512.))
                .gap_1()
                .child(
                    text(title)
                        .text_size(px(16.))
                        .line_height(px(24.))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    text(description)
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(|| theme().secondary_foreground),
                ),
        )
        .child(
            button()
                .flex_row()
                .justify_between()
                .items_center()
                .w(px(144.))
                .h(px(36.))
                .px_3()
                .border_1()
                .border_color(|| theme().border)
                .bg(|| theme().background)
                .rounded(px(8.))
                .hover(|s| s.bg(|| theme().muted))
                .on_press(move || {
                    let menu = popup_menu(items.clone());
                    spawn(async move {
                        menu.await;
                    });
                })
                .child(
                    text(label)
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(icon(Lucide::ChevronDown).text_color(|| theme().accent_foreground)),
        )
        .into_element()
}

pub(super) fn settings() -> AnyElement {
    let title = tr("App settings", "应用设置");
    let mode = global::<Appearance>();
    let languages = [
        ("English", "en-US", Language::English),
        ("简体中文", "zh-CN", Language::Chinese),
    ];
    let appearance = dynamic(move || {
        let active = mode.get();
        let choices = [
            (tr("System", "跟随系统"), "System", Appearance::System),
            (tr("Light", "浅色"), "Light", Appearance::Light),
            (tr("Dark", "深色"), "Dark", Appearance::Dark),
        ];
        let mut selected = choices[0].0;
        let items = choices
            .into_iter()
            .map(|(label, key, value)| {
                if active == value {
                    selected = label;
                }
                MenuItem::new(label)
                    .checked(active == value)
                    .on_select(move || {
                        if Storage::set_item(APPEARANCE, key).is_err() {
                            notify(tr("Could not save appearance.", "无法保存外观设置").into());
                            return;
                        }
                        set_color_scheme(value);
                        mode.set(value);
                    })
            })
            .collect();
        preference(
            tr("Theme", "主题"),
            tr(
                "Choose a light or dark appearance, or match your system setting.",
                "选择应用使用浅色、深色或跟随系统外观",
            ),
            selected,
            items,
        )
    });
    let items = languages
        .into_iter()
        .map(|(label, key, value)| {
            MenuItem::new(label)
                .checked(global::<Language>().get_untracked() == value)
                .on_select(move || {
                    if Storage::set_item(LANGUAGE, key).is_err() {
                        notify(tr("Could not save language.", "无法保存语言设置").into());
                        return;
                    }
                    apply_language(key);
                })
        })
        .collect();
    let language = preference(
        tr("Language", "语言"),
        tr(
            "Choose the language used throughout the application.",
            "选择应用界面使用的显示语言",
        ),
        tr("English", "简体中文"),
        items,
    );
    let description = tr(
        "Manage the application's appearance and language preferences. Changes apply immediately.",
        "管理应用的外观与语言偏好，修改会立即生效",
    );
    let body = view()
        .w(relative(1.))
        .max_w(px(768.))
        .self_center()
        .child(heading(title))
        .child(
            text(description)
                .mt_2()
                .max_w(px(576.))
                .text_size(px(15.))
                .line_height(px(20.))
                .text_color(|| theme().secondary_foreground),
        )
        .child(
            view()
                .mt_8()
                .rounded(px(12.))
                .border_1()
                .border_color(|| theme().border)
                .bg(|| theme().card)
                .child(appearance)
                .child(view().h(px(1.)).bg(|| theme().border))
                .child(language),
        );
    view()
        .flex_1()
        .child(header(title, None))
        .child(scroll().flex_1().child(view().p_6().child(body)))
        .into_element()
}
