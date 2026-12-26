use nsh_core::{i18n::Translations, platform::Locale};
use std::sync::{
    self,
    atomic::{AtomicBool, Ordering},
};

// Tokio workers persist errors outside the NSH surface where t! reads its globals.
pub(crate) static ERRORS: sync::LazyLock<Translations> = sync::LazyLock::new(|| {
    Translations::from_json(concat!(
        r#"{"en":"#,
        include_str!("../i18n/locales/errors.en.json"),
        r#","zh-CN":"#,
        include_str!("../i18n/locales/errors.zh-CN.json"),
        "}"
    ))
    .expect("Embedded NSH error catalogs must map translation keys to strings")
});

static USE_CHINESE: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_locale(locale: &str) {
    USE_CHINESE.store(
        Locale::parse(locale).is_some_and(|tag| tag.language() == "zh"),
        Ordering::Relaxed,
    );
}

pub(crate) fn current_locale() -> &'static str {
    if USE_CHINESE.load(Ordering::Relaxed) {
        "zh-CN"
    } else {
        "en-US"
    }
}
