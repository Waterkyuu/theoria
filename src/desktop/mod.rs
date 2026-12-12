//! Native Shell desktop. UI signals stay on the engine thread. Tokio owns service work.
mod benchmark;
mod services;
mod settings;
mod shell;
mod skills;
mod work;

use crate::{
    error::{AppError, DisplayError},
    RUNTIME,
};
use nsh_base::{button, input, theme};
use nsh_core::{element::desktop::window, prelude::*};
#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;
use services::Services;
use std::{future::Future, sync::Arc};

const APP_ID: &str = "com.theoria.desktop";

/// Starts the platform's event loop on the main thread, without a JavaScript VM.
pub fn run() -> impl std::process::Termination {
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<Theoria>().app_id(APP_ID).tokens(
            nsh_base::tokens_of(Some(include_str!("theme.json"))).expect("valid Theoria palette"),
        )),
        platform::AppOptions {
            app_id: APP_ID.into(),
            title: "Theoria".into(),
            size: (1120, 720),
            ..Default::default()
        },
    )
}

#[derive(Clone, PartialEq, Eq, Default)]
enum Page {
    #[default]
    Compose,
    Board,
    Work(String),
    Benchmark(String),
    Benchmarks,
    Skills,
    Settings,
    Agents,
}

fn page() -> Signal<Page> {
    global::<Page>()
}
fn workspace() -> Signal<Option<String>> {
    global::<Option<String>>()
}
fn revision() -> Signal<u64> {
    global::<u64>()
}
fn refresh() {
    revision().update(|n| *n += 1);
}
fn notify(message: String) {
    global::<String>().set(message);
}
fn report(error: AppError) {
    notify(DisplayError::from(error).message);
}

/// A page owns its callback. Navigating away drops the listener but leaves any
/// running agent under the execution service's control.
fn request<T, F>(
    job: impl FnOnce(Arc<Services>) -> F,
    done: impl FnOnce(Result<T, AppError>) + 'static,
) where
    T: Send + 'static,
    F: Future<Output = Result<T, AppError>> + Send + 'static,
{
    let Some(services) = global::<Option<Arc<Services>>>().get_untracked() else {
        done(Err(AppError::WorkerFailed));
        return;
    };
    let worker = RUNTIME.spawn(job(services));
    spawn(async move {
        done(worker.await.unwrap_or(Err(AppError::WorkerFailed)));
    });
}

fn submit<T, F>(job: impl FnOnce(Arc<Services>) -> F, done: impl FnOnce(T) + 'static)
where
    T: Send + 'static,
    F: Future<Output = Result<T, AppError>> + Send + 'static,
{
    request(job, move |result| match result {
        Ok(data) => done(data),
        Err(error) => report(error),
    });
}

#[component]
fn Theoria() -> impl IntoElement {
    use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes};
    settings::load();
    let mut bar = TitleBarOptions::default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(44.));
    bar.controls_offset = Some(point(px(14.), px(20.)));
    let mut attributes = WindowAttributes::default();
    attributes.title_bar = Some(bar);
    attributes.min_size = Some(Some(size(px(840.), px(600.))));
    window()
        .id("main")
        .attributes(attributes)
        .title("Theoria")
        .restore_bounds(true)
        .content(|| surface(dirs::data_dir().map(|dir| dir.join(APP_ID))))
}

fn surface(directory: Option<std::path::PathBuf>) -> impl IntoElement {
    let directory = stored(directory);
    let services = global::<Option<Arc<Services>>>();
    let problem = signal(None::<String>);
    let open = move || {
        problem.set(None);
        let root = directory.get();
        let worker = RUNTIME.spawn(async move {
            Services::open(root.ok_or(AppError::WorkspaceFilesystemFailed)?).await
        });
        spawn(async move {
            match worker.await.unwrap_or(Err(AppError::WorkerFailed)) {
                Ok(state) => services.set(Some(Arc::new(state))),
                Err(error) => problem.set(Some(DisplayError::from(error).message)),
            }
        });
    };
    if services.with_untracked(Option::is_none) {
        open();
    }
    view()
        .flex_1()
        .bg(|| theme().background)
        .text_color(|| theme().foreground)
        .child(dynamic(move || {
            if services.with(Option::is_some) {
                global::<settings::Language>().get();
                return shell::shell().into_element();
            }
            let panel = view()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_3()
                .child(heading("Theoria"));
            match problem.get() {
                Some(message) => panel
                    .child(caption(message))
                    .child(action(tr("Retry", "重试"), open))
                    .into_element(),
                None => panel
                    .child(caption(tr(
                        "Opening local workspace…",
                        "正在打开本地工作区…",
                    )))
                    .into_element(),
            }
        }))
}

fn content() -> AnyElement {
    let notice = global::<String>();
    view()
        .flex_1()
        .min_w(px(0.))
        .child(dynamic(move || {
            let message = notice.get();
            (!message.is_empty()).then(|| {
                view()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .p_2()
                    .bg(|| theme().muted)
                    .child(text(message).flex_1().text_sm())
                    .child(action(tr("Dismiss", "关闭"), move || {
                        notice.set(String::new())
                    }))
            })
        }))
        .child(dynamic(|| {
            workspace().get();
            match page().get() {
                Page::Compose => work::compose(),
                Page::Board => shell::board(),
                Page::Work(id) => work::detail(id),
                Page::Benchmark(id) => benchmark::detail(id),
                Page::Benchmarks => benchmark::library(),
                Page::Skills => skills::library(),
                Page::Settings => settings::settings(),
                Page::Agents => header(tr("Agent access", "Agent 接入"), None),
            }
        }))
        .into_element()
}

fn tr(en: &'static str, zh: &'static str) -> &'static str {
    match global::<settings::Language>().get_untracked() {
        settings::Language::English => en,
        settings::Language::Chinese => zh,
    }
}

fn header(title: impl Into<String>, trailing: Option<AnyElement>) -> AnyElement {
    view()
        .flex_row()
        .h(px(44.))
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .pl(|| px(if shell::collapsed() { 128. } else { 24. }))
        .pr_6()
        .window_drag(true)
        .border_b_1()
        .border_color(|| theme().border)
        .child(
            text(title.into())
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(14.))
                .text_color(|| theme().secondary_foreground),
        )
        .children(trailing)
        .into_element()
}

fn action(label: impl Into<String>, on_press: impl Fn() + 'static) -> AnyElement {
    button()
        .on_press(on_press)
        .rounded_md()
        .px_3()
        .py_2()
        .border_1()
        .border_color(|| theme().border)
        .bg(|| theme().background)
        .hover(|s| s.bg(|| theme().muted))
        .active(|s| s.opacity(0.65))
        .child(
            text(label.into())
                .text_sm()
                .text_color(|| theme().foreground),
        )
        .into_element()
}

fn primary(label: impl Into<String>, on_press: impl Fn() + 'static) -> AnyElement {
    button()
        .on_press(on_press)
        .rounded_md()
        .px_3()
        .py_2()
        .border_1()
        .border_color(|| theme().primary)
        .bg(|| theme().primary)
        .hover(|s| s.opacity(0.85))
        .active(|s| s.opacity(0.65))
        .child(
            text(label.into())
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(|| theme().primary_foreground),
        )
        .into_element()
}

fn field(placeholder: &'static str, value: Signal<String>) -> AnyElement {
    input()
        .value(move || value.get())
        .on_change(move |v: &str| value.set(v.to_owned()))
        .placeholder(placeholder)
        .text_sm()
        .text_color(|| theme().foreground)
        .border_1()
        .border_color(|| theme().input)
        .rounded_md()
        .px_3()
        .py_2()
        .into_element()
}

fn heading(title: impl Into<String>) -> AnyElement {
    text(title.into())
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(28.))
        .line_height(px(34.))
        .font_family("SF Pro Rounded")
        .text_color(|| theme().foreground)
        .into_element()
}

fn caption(label: impl Into<String>) -> AnyElement {
    text(label.into())
        .text_sm()
        .text_color(|| theme().muted_foreground)
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_engine::{EngineConfig, Root};
    use nsh_testing::Headless;

    #[component]
    pub(super) fn TestApp() -> impl IntoElement {
        let dir = tempfile::tempdir().expect("temporary desktop data");
        let root = dir.path().to_owned();
        cleanup(move || drop(dir));
        surface(Some(root))
    }

    #[test]
    fn default_window_preserves_the_desktop_layout() -> Result<(), String> {
        let config = EngineConfig::new(Root::of::<TestApp>());
        // ApproxTextEngine wraps the English subtitle one line earlier than CoreText.
        #[cfg(target_os = "macos")]
        let app = Headless::start_with_text_engine(config, platform::CoreTextEngine::default);
        #[cfg(not(target_os = "macos"))]
        let app = Headless::start(config);
        let mut app = app.map_err(|err| err.to_string())?;
        app.set_viewport(size(px(1120.), px(720.)))?;
        app.wait_for("id:task-composer")?;
        let sidebar = app.screen().layout("id:sidebar")?.unwrap().bounds;
        assert_eq!(sidebar.size.width, px(287.));
        let composer = app.screen().layout("id:task-composer")?.unwrap().bounds;
        assert_eq!(composer.size, size(px(720.), px(147.)));
        assert!((composer.origin.x.0 - 344.).abs() <= 0.5);
        assert_eq!(composer.origin.y, px(525.));
        app.press("Skill Library")?;
        app.wait_for("id:skills-table")?;
        let table = app.screen().layout("id:skills-table")?.unwrap().bounds;
        assert_eq!(table.origin.x, px(311.));
        #[cfg(target_os = "macos")]
        assert_eq!(table.origin.y, px(254.));
        assert_eq!(table.size, size(px(785.), px(136.)));
        Ok(())
    }

    #[test]
    fn new_workspace_can_mount_a_skill_for_its_composer() {
        let mut app = Headless::start(EngineConfig::new(Root::of::<TestApp>())).unwrap();
        app.set_viewport(size(px(1160.), px(760.))).unwrap();
        app.wait_for("Add workspace").unwrap();
        app.press("Add workspace").unwrap();
        app.type_text("text:Workspace name", "Local project")
            .unwrap();
        app.press("role:button[Create]").unwrap();
        app.wait_for_gone("New workspace", std::time::Duration::from_secs(5))
            .unwrap();
        app.wait_for("Describe a task, type / to select a running Agent")
            .unwrap();
        app.wait_for("Local project").unwrap();
        app.press("Skill Library").unwrap();
        app.press("Add skill").unwrap();
        app.press("Create in Theoria").unwrap();
        app.press("Simple creation").unwrap();
        app.type_text("id:skill-name", "Review").unwrap();
        app.type_text("id:skill-description", "Review code")
            .unwrap();
        app.type_text("id:skill-content", "Check changes").unwrap();
        app.press("Create skill").unwrap();
        app.wait_for("Mount").unwrap();
        app.press("Mount").unwrap();
        app.press("role:button[Mount] >> nth=1").unwrap();
        app.wait_for("Unmount").unwrap();
        app.press("Done").unwrap();
        app.press("Local project").unwrap();
        app.wait_for("role:button[1 skills]").unwrap();
        app.press("role:button[1 skills]").unwrap();
        app.wait_for("Review").unwrap();
        assert!(app.screen().shows("Review"));
    }
}
