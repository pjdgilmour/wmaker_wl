pub mod background;
pub mod catalog;
pub mod client;
pub mod defaults;
pub mod icons;
pub mod menu_parser;
pub mod plist;
pub mod scale;
pub mod session;
pub mod shortcuts;
pub mod widgets;

pub fn messages_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|k| std::env::var(k).ok().filter(|s| !s.is_empty()))
}

pub fn portuguese() -> bool {
    messages_locale().is_some_and(|s| s.split(['_', '.', '@']).next() == Some("pt"))
}
