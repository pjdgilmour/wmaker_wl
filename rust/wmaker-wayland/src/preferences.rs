use crate::plist::{domain, Value};
use yard_rs::port::{RIGHT, TOP, VERTICAL};

pub struct Launcher {
    pub name: String,
    pub args: Vec<String>,
    pub index: usize,
    pub command: String,
    pub auto_launch: bool,
}
pub struct TypeStyle {
    pub font: Option<ab_glyph::FontArc>,
    pub px: f32,
    pub color: [u8; 3],
}
pub struct MenuTheme {
    pub title: TypeStyle,
    pub text: TypeStyle,
    pub heading: [u8; 3],
    pub back: [u8; 3],
    pub highlight: [u8; 3],
    pub selected: [u8; 3],
    pub disabled: [u8; 3],
}

pub struct Preferences {
    pub raise_delay: u32,
    pub shortcuts: wmaker_wayland::shortcuts::Shortcuts,
    pub corners: crate::corners::Corners,
    pub align_submenus: bool,
    pub vi_menus: bool,
    pub flat_menu: bool,
    pub single_texture_menu: bool,
    pub borders: (i32, i32),
    pub desktop_buttons: [String; 5],
    pub(crate) wheel: crate::input::DesktopWheel,
    pub wheel_focus: bool,
    pub ignore_focus_click: bool,
    pub desktop_mouse: bool,
    pub single_click: bool,
    pub disable_miniwindows: bool,
    pub disable_blinking: bool,
    pub circulate_raise: bool,
    pub cycle_all_workspaces: bool,
    pub cycle_active_head_only: bool,
    pub cycle_ignore_minimized: bool,
    pub show_clip_title: bool,
    pub clip_font: TypeStyle,
    pub icon_font: TypeStyle,
    pub icon_title_back: [u8; 3],
    pub menu_theme: MenuTheme,
    pub dock_command: Vec<String>,
    pub scale: f64,
    pub texture: wmaker_wayland::background::Background,
    pub resistance: i32,
    pub attraction: bool,
    pub sloppy_focus: bool,
    pub save_on_exit: bool,
    pub auto_focus: bool,
    pub cycle_workspaces: bool,
    pub advance_workspace: bool,
    pub icon_size: i32,
    pub snapping: Option<crate::grabs::move_grab::Snapping>,
    pub auto_arrange_icons: bool,
    pub terminal: Vec<String>,
    pub yard: i32,
    pub dock: bool,
    pub clip: bool,
    pub dock_right: bool,
    pub dock_lowered: bool,
    pub clip_lowered: Vec<bool>,
    pub workspace_names: Vec<String>,
    pub menu: Value,
    pub menu_shortcuts: Vec<crate::shell::Action>,
    pub launchers: Vec<Launcher>,
    pub icons: wmaker_wayland::icons::Icons,
    pub frame: crate::frame::Theme,
    pub background: [f32; 4],
    pub placement: String,
    pub place_origin: (i32, i32),
    pub double_click_ms: u32,
    pub double_click_maximize: bool,
}

// src/workspace.c wWorkspaceRestoreState accepts both dictionaries and
// the original array of names. Workspace zero exists even on first launch.
pub fn workspace_names(workspaces: &[Value]) -> Vec<String> {
    (0..workspaces
        .len()
        .clamp(1, wmaker_wayland::session::MAX_WORKSPACES))
        .map(|i| {
            workspaces
                .get(i)
                .and_then(|v| v.get("Name").string().or_else(|| v.string()))
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Workspace {}", i + 1))
        })
        .collect()
}

impl Preferences {
    pub fn load() -> Self {
        let wm = domain("WindowMaker");
        let menu = Value::Empty;
        let shortcuts = wmaker_wayland::shortcuts::Shortcuts::load(&wm);
        let menu_shortcuts = Vec::new();
        let state = domain("WMState");
        let dock = state.get("Dock");
        let read = |key| wm.get(key).string();
        let flag = |key| {
            matches!(
                read(key).unwrap_or("no").to_ascii_lowercase().as_str(),
                "yes" | "true" | "1"
            )
        };
        let dock_right = dock
            .get("Position")
            .string()
            .is_none_or(|p| p.starts_with('-'));
        let terminal = terminal_command();
        let mut dock_command = crate::restore::preferences_command();
        let mut launchers = Vec::new();
        for (index, item) in dock.get("Applications").array().iter().enumerate() {
            if item.get("Name").string() == Some("Logo.WMDock") {
                if let Some(s) = item
                    .get("Command")
                    .string()
                    .filter(|s| !s.contains("wprefs") && !s.ends_with("WPrefs") && *s != "-")
                {
                    if let Some(args) = shlex::split(s).filter(|v| !v.is_empty()) {
                        dock_command = args;
                    }
                }
                continue;
            }
            let Some(command) = item.get("Command").string() else {
                continue;
            };
            let mut args: Vec<_> = token_rs::port::split(command).collect();
            match args.first().map(String::as_str) {
                None | Some("-") => continue,
                Some("xterm") if args.len() == 1 => args.clone_from(&terminal),
                _ => {}
            }
            launchers.push(Launcher {
                name: item.get("Name").string().unwrap_or(&args[0]).to_owned(),
                args,
                index,
                command: command.into(),
                auto_launch: item.get("AutoLaunch").string().is_some_and(|s| {
                    matches!(s.to_ascii_lowercase().as_str(), "yes" | "1" | "true")
                }),
            });
        }
        let workspace_names = workspace_names(state.get("Workspaces").array());
        let frame_color = |key, fallback| {
            solid_background(wm.get(key))
                .map(to_rgb)
                .unwrap_or(fallback)
        };
        let label_color = |key, fallback| {
            read(key)
                .and_then(parse_color)
                .map(to_rgb)
                .unwrap_or(fallback)
        };
        let font_pattern = read("WindowTitleFont").unwrap_or("Sans:bold:pixelsize=12");
        let style = |key, default: &str, px, color| {
            let pattern = read(key).unwrap_or(default);
            TypeStyle {
                font: crate::frame::load_font(pattern),
                px: wmaker_wayland::widgets::font_size(pattern, px),
                color,
            }
        };
        Self {
            shortcuts,
            menu_shortcuts,
            corners: crate::corners::Corners::load(&wm),
            align_submenus: flag("AlignSubmenus"),
            vi_menus: flag("ViKeyMenus"),
            single_texture_menu: read("MenuStyle")
                .is_some_and(|s| s.eq_ignore_ascii_case("singletexture")),
            flat_menu: read("MenuStyle").is_some_and(|s| s.eq_ignore_ascii_case("flat")),
            borders: {
                let d = read("WorkspaceBorderSize")
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(0)
                    .clamp(0, 5);
                match read("WorkspaceBorder")
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "leftright" => (d, 0),
                    "topbottom" => (0, d),
                    "alldirections" => (d, d),
                    _ => (0, 0),
                }
            },
            desktop_buttons: [
                "MouseLeftButtonAction",
                "MouseRightButtonAction",
                "MouseMiddleButtonAction",
                "MouseBackwardButtonAction",
                "MouseForwardButtonAction",
            ]
            .map(|k| read(k).unwrap_or("None").to_ascii_lowercase()),
            wheel: crate::input::DesktopWheel::new(
                read("MouseWheelAction"),
                read("MouseWheelTiltAction"),
            ),
            wheel_focus: flag("MouseWheelFocus"),
            ignore_focus_click: flag("IgnoreFocusClick"),
            desktop_mouse: !flag("DisableWSMouseActions"),
            raise_delay: read("RaiseDelay").and_then(|s| s.parse().ok()).unwrap_or(0),
            dock_command,
            single_click: flag("SingleClickLaunch"),
            disable_miniwindows: flag("DisableMiniwindows"),
            disable_blinking: flag("DisableBlinking"),
            circulate_raise: flag("CirculateRaise"),
            cycle_all_workspaces: flag("CycleAllWorkspaces"),
            cycle_active_head_only: flag("CycleActiveHeadOnly"),
            cycle_ignore_minimized: flag("CycleIgnoreMinimized"),
            show_clip_title: flag("ShowClipTitle"),
            icon_font: style(
                "IconTitleFont",
                "Sans",
                9.,
                label_color("IconTitleColor", [255; 3]),
            ),
            icon_title_back: label_color("IconTitleBack", [0; 3]),
            clip_font: style(
                "ClipTitleFont",
                "Sans:bold",
                10.,
                label_color("ClipTitleColor", [0; 3]),
            ),
            menu_theme: MenuTheme {
                title: style(
                    "MenuTitleFont",
                    "Sans:bold",
                    12.,
                    label_color("MenuTitleColor", [255; 3]),
                ),
                text: style(
                    "MenuTextFont",
                    "Sans",
                    12.,
                    label_color("MenuTextColor", [0; 3]),
                ),
                heading: frame_color("MenuTitleBack", [0; 3]),
                back: frame_color("MenuTextBack", [170; 3]),
                highlight: label_color("HighlightColor", [255; 3]),
                disabled: label_color("MenuDisabledColor", [127; 3]),
                selected: label_color("HighlightTextColor", [0; 3]),
            },
            scale: wmaker_wayland::scale::factor(wm.get(wmaker_wayland::scale::KEY)),
            texture: wmaker_wayland::background::Background::from_defaults(wm.clone()),
            resistance: read("EdgeResistance")
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(30)
                .clamp(0, 10000)
                * 20
                / 30,
            attraction: flag("Attraction"),
            save_on_exit: flag("SaveSessionOnExit"),
            auto_focus: flag("AutoFocus"),
            cycle_workspaces: flag("CycleWorkspaces"),
            advance_workspace: flag("AdvanceToNewWorkspace"),
            sloppy_focus: read("FocusMode").is_some_and(|s| {
                matches!(
                    s.to_ascii_lowercase().as_str(),
                    "sloppy" | "semiauto" | "auto"
                )
            }),
            menu,
            workspace_names,
            launchers,
            icons: wmaker_wayland::icons::Icons::new(domain("WMWindowAttributes"), &wm),
            terminal,
            auto_arrange_icons: flag("AutoArrangeIcons"),
            dock_right,
            dock_lowered: dock
                .get("Lowered")
                .string()
                .is_some_and(|s| s.eq_ignore_ascii_case("YES")),
            clip_lowered: state
                .get("Workspaces")
                .array()
                .iter()
                .map(|ws| {
                    ws.get("Clip")
                        .get("Lowered")
                        .string()
                        .is_none_or(|s| s.eq_ignore_ascii_case("YES"))
                })
                .collect(),
            snapping: flag("WindowSnapping").then(|| crate::grabs::move_grab::Snapping {
                edge: read("SnapEdgeDetect")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(1),
                corner: read("SnapCornerDetect")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(10),
                maximize: flag("SnapToTopMaximizesFullscreen"),
            }),
            double_click_ms: read("DoubleClickTime")
                .and_then(|s| s.parse().ok())
                .unwrap_or(250),
            double_click_maximize: flag("DbClickFullScreen"),
            dock: !flag("DisableDock"),
            clip: !flag("DisableClip"),
            yard: icon_position(read("IconPosition").unwrap_or("blh")),
            icon_size: read("IconSize")
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(64)
                .clamp(16, 256),
            frame: crate::frame::Theme {
                justify: match read("TitleJustify")
                    .unwrap_or("center")
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "left" => -1,
                    "right" => 1,
                    _ => 0,
                },
                textures: wm.clone(),
                border: label_color("FrameBorderColor", [0; 3]),
                selected_border: label_color("FrameSelectedBorderColor", [255; 3]),
                focused_border: label_color("FrameFocusedBorderColor", [0; 3]),
                owner: frame_color("PTitleBack", [102; 3]),
                owner_text: label_color("PTitleColor", [255; 3]),
                active: frame_color("FTitleBack", [0; 3]),
                inactive: frame_color("UTitleBack", [170; 3]),
                active_text: label_color("FTitleColor", [255; 3]),
                inactive_text: label_color("UTitleColor", [0; 3]),
                grip: frame_color("ResizebarBack", [170; 3]),
                font_px: wmaker_wayland::widgets::font_size(font_pattern, 12.),
                font: crate::frame::load_font(font_pattern.trim().trim_matches('"')),
            },
            background: solid_background(wm.get("WorkspaceBack")).unwrap_or([
                80.0 / 255.0,
                80.0 / 255.0,
                117.0 / 255.0,
                1.0,
            ]),
            placement: read("WindowPlacement")
                .unwrap_or("auto")
                .to_ascii_lowercase(),
            place_origin: {
                let pair = wm.get("WindowPlaceOrigin").array();
                let n = |i: usize| {
                    pair.get(i)
                        .and_then(Value::string)
                        .and_then(|s| s.parse::<i32>().ok())
                        .unwrap_or(0)
                        .clamp(0, 32767)
                };
                (n(0), n(1))
            },
        }
    }
}

fn terminal_command() -> Vec<String> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(args) = std::env::var("WMAKER_TERMINAL")
        .ok()
        .and_then(|s| shlex::split(&s))
        .filter(|args| args.first().is_some_and(|s| !s.is_empty()))
    {
        return args;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    for program in [
        "weston-terminal",
        "foot",
        "alacritty",
        "kitty",
        "ptyxis",
        "kgx",
    ] {
        if std::env::split_paths(&path).any(|dir| {
            dir.join(program)
                .metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        }) {
            return vec![program.into()];
        }
    }
    vec!["weston-terminal".into()]
}

fn icon_position(code: &str) -> i32 {
    match code.to_ascii_lowercase().as_bytes() {
        [v @ (b't' | b'b'), h @ (b'l' | b'r'), axis @ (b'v' | b'h')] => {
            (i32::from(*v == b't') * TOP)
                | (i32::from(*h == b'r') * RIGHT)
                | (i32::from(*axis == b'v') * VERTICAL)
        }
        _ => 0,
    }
}

fn solid_background(value: &Value) -> Option<[f32; 4]> {
    let [kind, color] = value.array() else {
        return None;
    };
    if !kind.string()?.eq_ignore_ascii_case("solid") {
        return None;
    }
    parse_color(color.string()?)
}

fn to_rgb(value: [f32; 4]) -> [u8; 3] {
    [value[0], value[1], value[2]].map(|v| (v * 255.0).round() as u8)
}

fn parse_color(value: &str) -> Option<[f32; 4]> {
    let [r, g, b] = wmaker_wayland::background::parse_color(value.trim_matches('"'))?
        .map(|x| f32::from(x) / 255.);
    Some([r, g, b, 1.])
}

/// Follow atomic domain replacements from WPrefs, wdwrite and wmsetbg.
/// Avoid closing a user's open menu or changing geometry during a grab.
pub fn watch(
    events: &mut smithay::reexports::calloop::EventLoop<crate::CalloopData>,
) -> Result<(), Box<dyn std::error::Error>> {
    use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
    use std::{os::unix::fs::MetadataExt, time::Duration};
    let files: Vec<_> = ["WindowMaker", "WMState", "WMRootMenu", "WMWindowAttributes"]
        .into_iter()
        .filter_map(|name| wmaker_wayland::defaults::domain_path(name).ok())
        .collect();
    let snapshot = move || {
        files
            .iter()
            .map(|p| {
                p.metadata()
                    .ok()
                    .map(|m| (m.ino(), m.mtime(), m.mtime_nsec(), m.len()))
            })
            .collect::<Vec<_>>()
    };
    let mut last = snapshot();
    let interval = Duration::from_millis(500);
    events
        .handle()
        .insert_source(Timer::from_duration(interval), move |_, _, data| {
            let state = &mut data.state;
            if state.shell.menu.is_none()
                && !state.seat.get_pointer().is_some_and(|p| p.is_grabbed())
            {
                let next = snapshot();
                if next != last {
                    last = next;
                    state.reload_preferences();
                }
            }
            TimeoutAction::ToDuration(interval)
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_solid_plist() {
        let solid_background = |s| {
            crate::plist::parse(s)
                .as_ref()
                .and_then(super::solid_background)
        };
        assert_eq!(icon_position("TrV"), 7);
        assert_eq!(icon_position("blh"), 0);
        assert_eq!(
            solid_background("(solid, \"rgb:f/00/ffff\")"),
            Some([1.0, 0.0, 1.0, 1.0])
        );
        assert_eq!(
            solid_background("(solid, \"#0f0\")"),
            Some([0.0, 1.0, 0.0, 1.0])
        );
        assert!(solid_background("(gradient, \"#000\", \"#fff\")").is_none());
        assert!(solid_background("(solid, \"#☀\")").is_none());
    }
}
