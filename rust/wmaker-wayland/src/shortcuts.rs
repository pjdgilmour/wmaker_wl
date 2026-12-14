//! Bindings shared by WPrefs and the compositor. We match XKB base symbols
//! with explicit modifiers as in Window Maker's keyboard shortcuts panel.
use crate::{defaults, plist::Value};
use smithay::input::keyboard::{xkb, Keysym, ModifiersState};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowOption {
    KeepOnTop,
    KeepAtBottom,
    Omnipresent,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MarkOp {
    Set,
    Unset,
    Bring,
    Jump,
    Swap,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Shortcut {
    Mark(MarkOp),
    Select,
    ToggleOption(WindowOption),
    WindowShortcut(usize),
    RootMenu,
    MenuEntry(usize),
    WindowList,
    WindowMenu,
    Run,
    Exit,
    Miniaturize,
    MinimizeAll,
    Center,
    Maximus,
    Raise,
    Lower,
    RaiseLower,
    Directional(i32, i32),
    Group(bool),
    LastWorkspace,
    MoveLast,
    // -1 first half, +1 second half, 0 full axis, 2 preserve axis.
    Resize(i32, i32),
    Close,
    Maximize,
    Shade,
    FocusNext,
    FocusPrev,
    Workspace(usize),
    MoveTo(usize),
    Step(bool),
    MoveStep(bool),
    Layer(bool),
    MoveLayer(bool),
    Monitor(bool),
    Relaunch,
    SwitchScreen,
    DockRaiseLower,
    ClipRaiseLower,
}
use Shortcut::*;

// WPrefs.app/KeyboardShortcuts.c, sorted by the first 20 bytes of the
// untranslated title as in cmpKeyOptions. XKB_MODELOCK is disabled.
pub const BINDINGS: &[(&str, &str, &str)] = &[
    (
        "PartialCaptureKey",
        "Capture a portion of the screen",
        "Capturar uma parte da tela",
    ),
    (
        "WindowCaptureKey",
        "Capture a window",
        "Capturar uma janela",
    ),
    (
        "ScreenCaptureKey",
        "Capture the entire screen",
        "Capturar a tela inteira",
    ),
    (
        "CenterKey",
        "Center active window",
        "Centralizar janela ativa",
    ),
    ("CloseKey", "Close active window", "Fechar janela ativa"),
    ("ExitKey", "Exit Window Maker", "Sair do Window Maker"),
    (
        "GroupNextKey",
        "Focus next group window",
        "Focar próxima janela do grupo",
    ),
    (
        "FocusNextKey",
        "Focus next window",
        "Focar/ativar próxima janela",
    ),
    (
        "GroupPrevKey",
        "Focus previous group window",
        "Focar janela anterior do grupo",
    ),
    (
        "FocusPrevKey",
        "Focus previous window",
        "Focar/ativar janela anterior",
    ),
    (
        "FocusWindowUpKey",
        "Focus the window above",
        "Focar a janela acima",
    ),
    (
        "FocusWindowDownKey",
        "Focus the window below",
        "Focar a janela abaixo",
    ),
    (
        "FocusWindowLeftKey",
        "Focus the window to the left",
        "Focar a janela à esquerda",
    ),
    (
        "FocusWindowRightKey",
        "Focus the window to the right",
        "Focar a janela à direita",
    ),
    (
        "HideKey",
        "Hide active application",
        "Esconder (hide) aplicação ativa",
    ),
    (
        "HideOthersKey",
        "Hide other applications",
        "Ocultar outras aplicações",
    ),
    (
        "WindowRelaunchKey",
        "Launch new instance of application",
        "Abrir nova instância da aplicação",
    ),
    ("LowerKey", "Lower active window", "Rebaixar janela ativa"),
    (
        "MarkBringKey",
        "Mark window: bring marked window here",
        "Trazer janela marcada",
    ),
    (
        "MarkJumpKey",
        "Mark window: jump to marked window",
        "Ir para janela marcada",
    ),
    (
        "MarkSetKey",
        "Mark window: set mark",
        "Definir marca na janela",
    ),
    (
        "MarkSwapKey",
        "Mark window: swap with marked window",
        "Trocar com janela marcada",
    ),
    (
        "MarkUnsetKey",
        "Mark window: unset mark",
        "Remover marca da janela",
    ),
    (
        "MaximizeKey",
        "Maximize active window",
        "Maximizar janela ativa",
    ),
    (
        "VMaximizeKey",
        "Maximize active window vertically",
        "Maximizar janela ativa verticalmente",
    ),
    (
        "HMaximizeKey",
        "Maximize active window horizontally",
        "Maximizar janela ativa horizontalmente",
    ),
    (
        "LHMaximizeKey",
        "Maximize active window left half",
        "Maximizar na metade esquerda",
    ),
    (
        "RHMaximizeKey",
        "Maximize active window right half",
        "Maximizar na metade direita",
    ),
    (
        "THMaximizeKey",
        "Maximize active window top half",
        "Maximizar na metade superior",
    ),
    (
        "BHMaximizeKey",
        "Maximize active window bottom half",
        "Maximizar na metade inferior",
    ),
    (
        "TLCMaximizeKey",
        "Maximize active window top left corner",
        "Maximizar no canto superior esquerdo",
    ),
    (
        "TRCMaximizeKey",
        "Maximize active window top right corner",
        "Maximizar no canto superior direito",
    ),
    (
        "BLCMaximizeKey",
        "Maximize active window bottom left corner",
        "Maximizar no canto inferior esquerdo",
    ),
    (
        "BRCMaximizeKey",
        "Maximize active window bottom right corner",
        "Maximizar no canto inferior direito",
    ),
    (
        "MiniaturizeKey",
        "Miniaturize active window",
        "Miniaturizar janela ativa",
    ),
    (
        "MinimizeAllKey",
        "Miniaturize all windows",
        "Miniaturizar todas as janelas",
    ),
    (
        "MoveTo6to12Head",
        "Move to left/top/right/bottom head",
        "Mover para monitor à esquerda/cima/direita/baixo",
    ),
    (
        "MoveTo12to6Head",
        "Move to right/bottom/left/top head",
        "Mover para monitor à direita/baixo/esquerda/cima",
    ),
    (
        "MoveToLastWorkspaceKey",
        "Move window to last used workspace",
        "Mover janela para a última área usada",
    ),
    (
        "MoveToNextWorkspaceKey",
        "Move window to next workspace",
        "Mover janela para a próxima área",
    ),
    (
        "MoveToNextWorkspaceLayerKey",
        "Move window to next ten workspaces",
        "Mover janela para as próximas 10 áreas",
    ),
    (
        "MoveToPrevWorkspaceKey",
        "Move window to previous workspace",
        "Mover janela para a área anterior",
    ),
    (
        "MoveToPrevWorkspaceLayerKey",
        "Move window to previous ten workspaces",
        "Mover janela para as 10 áreas anteriores",
    ),
    (
        "MoveToWorkspace1Key",
        "Move window to workspace 1",
        "Mover janela para área de trabalho 1",
    ),
    (
        "MoveToWorkspace2Key",
        "Move window to workspace 2",
        "Mover janela para área de trabalho 2",
    ),
    (
        "MoveToWorkspace3Key",
        "Move window to workspace 3",
        "Mover janela para área de trabalho 3",
    ),
    (
        "MoveToWorkspace4Key",
        "Move window to workspace 4",
        "Mover janela para área de trabalho 4",
    ),
    (
        "MoveToWorkspace5Key",
        "Move window to workspace 5",
        "Mover janela para área de trabalho 5",
    ),
    (
        "MoveToWorkspace6Key",
        "Move window to workspace 6",
        "Mover janela para área de trabalho 6",
    ),
    (
        "MoveToWorkspace7Key",
        "Move window to workspace 7",
        "Mover janela para área de trabalho 7",
    ),
    (
        "MoveToWorkspace8Key",
        "Move window to workspace 8",
        "Mover janela para área de trabalho 8",
    ),
    (
        "MoveToWorkspace9Key",
        "Move window to workspace 9",
        "Mover janela para área de trabalho 9",
    ),
    (
        "MoveToWorkspace10Key",
        "Move window to workspace 10",
        "Mover janela para área de trabalho 10",
    ),
    (
        "MoveResizeKey",
        "Move/Resize active window",
        "Mover/Redimensionar janela ativa",
    ),
    (
        "RootMenuKey",
        "Open applications menu",
        "Abrir menu de aplicações",
    ),
    (
        "WindowMenuKey",
        "Open window commands menu",
        "Abrir menu de comandos para janelas",
    ),
    (
        "WindowListKey",
        "Open window list menu",
        "Abrir lista de janelas",
    ),
    (
        "WorkspaceMapKey",
        "Open workspace pager",
        "Abrir paginador de áreas de trabalho",
    ),
    ("RaiseKey", "Raise active window", "Levantar janela ativa"),
    (
        "ClipRaiseLowerKey",
        "Raise/Lower Clip",
        "Levantar/Rebaixar Clip",
    ),
    (
        "DockRaiseLowerKey",
        "Raise/Lower Dock",
        "Levantar/Rebaixar Dock",
    ),
    (
        "RaiseLowerKey",
        "Raise/Lower window under mouse pointer",
        "Levantar/Rebaixar janela sob cursor",
    ),
    ("RunKey", "Run application", "Executar aplicação"),
    (
        "SelectKey",
        "Select active window",
        "Selectionar janela ativa",
    ),
    ("ShadeKey", "Shade active window", "Shadear janela ativa"),
    (
        "WindowShortcut1Key",
        "Shortcut for window 1",
        "Atalho para janela 1",
    ),
    (
        "WindowShortcut2Key",
        "Shortcut for window 2",
        "Atalho para janela 2",
    ),
    (
        "WindowShortcut3Key",
        "Shortcut for window 3",
        "Atalho para janela 3",
    ),
    (
        "WindowShortcut4Key",
        "Shortcut for window 4",
        "Atalho para janela 4",
    ),
    (
        "WindowShortcut5Key",
        "Shortcut for window 5",
        "Atalho para janela 5",
    ),
    (
        "WindowShortcut6Key",
        "Shortcut for window 6",
        "Atalho para janela 6",
    ),
    (
        "WindowShortcut7Key",
        "Shortcut for window 7",
        "Atalho para janela 7",
    ),
    (
        "WindowShortcut8Key",
        "Shortcut for window 8",
        "Atalho para janela 8",
    ),
    (
        "WindowShortcut9Key",
        "Shortcut for window 9",
        "Atalho para janela 9",
    ),
    (
        "WindowShortcut10Key",
        "Shortcut for window 10",
        "Atalho para janela 10",
    ),
    (
        "LastWorkspaceKey",
        "Switch to last used workspace",
        "Voltar à última área de trabalho",
    ),
    (
        "ScreenSwitchKey",
        "Switch to next screen/monitor",
        "Ir para a próxima tela ou monitor",
    ),
    (
        "NextWorkspaceLayerKey",
        "Switch to next ten workspaces",
        "Ir para as próximas 10 áreas de trabalho",
    ),
    (
        "NextWorkspaceKey",
        "Switch to next workspace",
        "Ir para próxima área de trabalho",
    ),
    (
        "PrevWorkspaceLayerKey",
        "Switch to previous ten workspaces",
        "Ir para as 10 áreas de trabalho anteriores",
    ),
    (
        "PrevWorkspaceKey",
        "Switch to previous workspace",
        "Ir para área de trabalho anterior",
    ),
    (
        "Workspace1Key",
        "Switch to workspace 1",
        "Ir para área de trabalho 1",
    ),
    (
        "Workspace2Key",
        "Switch to workspace 2",
        "Ir para área de trabalho 2",
    ),
    (
        "Workspace3Key",
        "Switch to workspace 3",
        "Ir para área de trabalho 3",
    ),
    (
        "Workspace4Key",
        "Switch to workspace 4",
        "Ir para área de trabalho 4",
    ),
    (
        "Workspace5Key",
        "Switch to workspace 5",
        "Ir para área de trabalho 5",
    ),
    (
        "Workspace6Key",
        "Switch to workspace 6",
        "Ir para área de trabalho 6",
    ),
    (
        "Workspace7Key",
        "Switch to workspace 7",
        "Ir para área de trabalho 7",
    ),
    (
        "Workspace8Key",
        "Switch to workspace 8",
        "Ir para área de trabalho 8",
    ),
    (
        "Workspace9Key",
        "Switch to workspace 9",
        "Ir para área de trabalho 9",
    ),
    (
        "Workspace10Key",
        "Switch to workspace 10",
        "Ir para área de trabalho 10",
    ),
    (
        "MaximusKey",
        "Tile active window",
        "Ajustar janela ao espaço livre",
    ),
    (
        "KeepAtBottomKey",
        "Toggle window at bottom status",
        "Alternar janela sempre no fundo",
    ),
    (
        "OmnipresentKey",
        "Toggle window omnipresent status",
        "Alternar janela onipresente",
    ),
    (
        "KeepOnTopKey",
        "Toggle window on top status",
        "Alternar janela sempre no topo",
    ),
];

// The compositor appends matching actions in WKBD_* order (src/keybind.h),
// independent of the alphabetical display order in WPrefs.
const ACTIONS: &[(&str, Shortcut)] = &[
    ("RootMenuKey", RootMenu),
    ("WindowMenuKey", WindowMenu),
    ("WindowListKey", WindowList),
    ("MiniaturizeKey", Miniaturize),
    ("MinimizeAllKey", MinimizeAll),
    ("MaximizeKey", Maximize),
    ("VMaximizeKey", Resize(2, 0)),
    ("HMaximizeKey", Resize(0, 2)),
    ("LHMaximizeKey", Resize(-1, 0)),
    ("RHMaximizeKey", Resize(1, 0)),
    ("THMaximizeKey", Resize(0, -1)),
    ("BHMaximizeKey", Resize(0, 1)),
    ("TLCMaximizeKey", Resize(-1, -1)),
    ("TRCMaximizeKey", Resize(1, -1)),
    ("BLCMaximizeKey", Resize(-1, 1)),
    ("BRCMaximizeKey", Resize(1, 1)),
    ("MaximusKey", Maximus),
    ("SelectKey", Select),
    ("KeepOnTopKey", ToggleOption(WindowOption::KeepOnTop)),
    ("KeepAtBottomKey", ToggleOption(WindowOption::KeepAtBottom)),
    ("OmnipresentKey", ToggleOption(WindowOption::Omnipresent)),
    ("RaiseKey", Raise),
    ("LowerKey", Lower),
    ("RaiseLowerKey", RaiseLower),
    ("ShadeKey", Shade),
    ("FocusNextKey", FocusNext),
    ("FocusPrevKey", FocusPrev),
    ("FocusWindowLeftKey", Directional(-1, 0)),
    ("FocusWindowRightKey", Directional(1, 0)),
    ("FocusWindowUpKey", Directional(0, -1)),
    ("FocusWindowDownKey", Directional(0, 1)),
    ("GroupNextKey", Group(true)),
    ("GroupPrevKey", Group(false)),
    ("CenterKey", Center),
    ("MarkSetKey", Mark(MarkOp::Set)),
    ("MarkUnsetKey", Mark(MarkOp::Unset)),
    ("MarkBringKey", Mark(MarkOp::Bring)),
    ("MarkJumpKey", Mark(MarkOp::Jump)),
    ("MarkSwapKey", Mark(MarkOp::Swap)),
    ("CloseKey", Close),
    ("DockRaiseLowerKey", DockRaiseLower),
    ("ClipRaiseLowerKey", ClipRaiseLower),
    ("Workspace1Key", Workspace(0)),
    ("Workspace2Key", Workspace(1)),
    ("Workspace3Key", Workspace(2)),
    ("Workspace4Key", Workspace(3)),
    ("Workspace5Key", Workspace(4)),
    ("Workspace6Key", Workspace(5)),
    ("Workspace7Key", Workspace(6)),
    ("Workspace8Key", Workspace(7)),
    ("Workspace9Key", Workspace(8)),
    ("Workspace10Key", Workspace(9)),
    ("NextWorkspaceKey", Step(true)),
    ("PrevWorkspaceKey", Step(false)),
    ("LastWorkspaceKey", LastWorkspace),
    ("NextWorkspaceLayerKey", Layer(true)),
    ("PrevWorkspaceLayerKey", Layer(false)),
    ("MoveToWorkspace1Key", MoveTo(0)),
    ("MoveToWorkspace2Key", MoveTo(1)),
    ("MoveToWorkspace3Key", MoveTo(2)),
    ("MoveToWorkspace4Key", MoveTo(3)),
    ("MoveToWorkspace5Key", MoveTo(4)),
    ("MoveToWorkspace6Key", MoveTo(5)),
    ("MoveToWorkspace7Key", MoveTo(6)),
    ("MoveToWorkspace8Key", MoveTo(7)),
    ("MoveToWorkspace9Key", MoveTo(8)),
    ("MoveToWorkspace10Key", MoveTo(9)),
    ("MoveToNextWorkspaceKey", MoveStep(true)),
    ("MoveToPrevWorkspaceKey", MoveStep(false)),
    ("MoveToLastWorkspaceKey", MoveLast),
    ("MoveToNextWorkspaceLayerKey", MoveLayer(true)),
    ("MoveToPrevWorkspaceLayerKey", MoveLayer(false)),
    ("WindowShortcut1Key", WindowShortcut(0)),
    ("WindowShortcut2Key", WindowShortcut(1)),
    ("WindowShortcut3Key", WindowShortcut(2)),
    ("WindowShortcut4Key", WindowShortcut(3)),
    ("WindowShortcut5Key", WindowShortcut(4)),
    ("WindowShortcut6Key", WindowShortcut(5)),
    ("WindowShortcut7Key", WindowShortcut(6)),
    ("WindowShortcut8Key", WindowShortcut(7)),
    ("WindowShortcut9Key", WindowShortcut(8)),
    ("WindowShortcut10Key", WindowShortcut(9)),
    ("MoveTo12to6Head", Monitor(true)),
    ("MoveTo6to12Head", Monitor(false)),
    ("WindowRelaunchKey", Relaunch),
    ("ScreenSwitchKey", SwitchScreen),
    ("RunKey", Run),
    ("ExitKey", Exit),
];
pub fn native(name: &str) -> bool {
    ACTIONS.iter().any(|(k, _)| *k == name)
}

#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
struct Chord {
    key: Keysym,
    ctrl: bool,
    shift: bool,
    alt: bool,
    logo: bool,
}
impl Chord {
    fn parse(value: &str) -> Option<Self> {
        let mut parts = value.rsplit('+').map(str::trim);
        let name = parts.next()?;
        if name.is_empty() || name.contains('\0') {
            return None;
        }
        let key = xkb::keysym_from_name(name, xkb::KEYSYM_CASE_INSENSITIVE);
        if key == Keysym::NoSymbol || key.is_modifier_key() {
            return None;
        }
        let mut chord = Self {
            key,
            ctrl: false,
            shift: false,
            alt: false,
            logo: false,
        };
        for part in parts {
            let flag = match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => &mut chord.ctrl,
                "shift" => &mut chord.shift,
                "alt" | "mod1" => &mut chord.alt,
                "super" | "logo" | "mod4" => &mut chord.logo,
                _ => return None,
            };
            if *flag {
                return None;
            }
            *flag = true;
        }
        // Ctrl+Alt+Backspace is reserved by the nested desktop.
        if chord.ctrl && chord.alt && chord.key == Keysym::BackSpace {
            return None;
        }
        Some(chord)
    }
}

fn parse_chain(text: &str) -> Option<Vec<Chord>> {
    let sequence: Vec<_> = text
        .split_ascii_whitespace()
        .map(Chord::parse)
        .collect::<Option<_>>()?;
    (!sequence.is_empty()).then_some(sequence)
}
pub fn valid(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("None") || parse_chain(value).is_some()
}
pub fn same(left: &str, right: &str) -> bool {
    matches!((parse_chain(left),parse_chain(right)),(Some(a),Some(b)) if a==b)
}
/// Preserve the bundled configuration, including intentionally unbound keys.
pub fn effective(wm: &Value, user: &Value, key: &str) -> String {
    let text = user
        .get(key)
        .string()
        .or_else(|| wm.get(key).string())
        .unwrap_or("None")
        .trim();
    if text.is_empty() || text.eq_ignore_ascii_case("None") {
        "None".into()
    } else {
        text.into()
    }
}

#[derive(Default)]
struct Node {
    children: HashMap<Chord, usize>,
    actions: Vec<Shortcut>,
}
pub struct Shortcuts {
    reserved: std::collections::HashSet<Chord>,
    nodes: Vec<Node>,
    current: usize,
    cancel: Option<Chord>,
    delay: Duration,
    last: Option<Instant>,
}
impl Shortcuts {
    pub fn load(wm: &Value) -> Self {
        let user = defaults::read("WindowMaker").unwrap_or_default();
        Self::from_domains(wm, &user)
    }
    fn bind(nodes: &mut Vec<Node>, chain: Vec<Chord>, action: Shortcut) {
        let mut node = 0;
        for chord in chain {
            node = if let Some(next) = nodes[node].children.get(&chord) {
                *next
            } else {
                let index = nodes.len();
                nodes.push(Node::default());
                nodes[node].children.insert(chord, index);
                index
            };
        }
        nodes[node].actions.push(action);
    }
    /// Root menu entries share the original keychain tree with desktop actions.
    pub fn bind_menu(&mut self, text: &str, index: usize) -> bool {
        let Some(chain) = parse_chain(text) else {
            return false;
        };
        Self::bind(&mut self.nodes, chain, Shortcut::MenuEntry(index));
        true
    }
    pub fn bound(&self, label: &str) -> bool {
        Chord::parse(label).is_some_and(|key| self.reserved.contains(&key))
    }
    fn from_domains(wm: &Value, user: &Value) -> Self {
        let mut nodes = vec![Node::default()];
        for &(key, action) in ACTIONS {
            let Some(chain) = parse_chain(&effective(wm, user, key)) else {
                continue;
            };
            Self::bind(&mut nodes, chain, action);
        }
        let delay = effective(wm, user, "KeychainTimeoutDelay")
            .parse::<i32>()
            .unwrap_or(500)
            .max(0);
        Self {
            reserved: nodes[0].children.keys().copied().collect(),
            nodes,
            current: 0,
            cancel: Chord::parse(&effective(wm, user, "KeychainCancelKey")),
            delay: Duration::from_millis(delay as u64),
            last: None,
        }
    }
    /// src/event.c handleKeyPress. None lets the focused client receive the
    /// event. An empty list consumes an unfinished, cancelled or invalid chain.
    pub fn lookup(&mut self, m: &ModifiersState, key: Keysym) -> Option<Vec<Shortcut>> {
        self.press(m, key, Instant::now())
    }
    fn press(&mut self, m: &ModifiersState, key: Keysym, now: Instant) -> Option<Vec<Shortcut>> {
        if key.is_modifier_key() {
            return None;
        }
        if self
            .last
            .is_some_and(|last| !self.delay.is_zero() && now.duration_since(last) >= self.delay)
        {
            self.current = 0;
            self.last = None;
        }
        let chord = Chord {
            key,
            ctrl: m.ctrl,
            alt: m.alt,
            shift: m.shift,
            logo: m.logo,
        };
        let active = self.current != 0;
        let next =
            if m.iso_level3_shift || m.iso_level5_shift || (active && self.cancel == Some(chord)) {
                None
            } else {
                self.nodes[self.current].children.get(&chord).copied()
            };
        let Some(index) = next else {
            self.current = 0;
            self.last = None;
            return active.then(Vec::new);
        };
        self.last = Some(now);
        if !self.nodes[index].children.is_empty() {
            self.current = index;
            return Some(Vec::new());
        }
        if !active || self.cancel.is_none() || self.nodes[self.current].children.len() < 2 {
            self.current = 0;
            self.last = None;
        }
        Some(self.nodes[index].actions.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plist::parse;
    #[test]
    fn shortcut_list_matches_the_classic_build() {
        let source = include_str!("../../../WPrefs.app/KeyboardShortcuts.c");
        let mut rows: Vec<_> = source
            .split("keyOptions[] = {")
            .nth(1)
            .unwrap()
            .split("#ifdef XKB_MODELOCK")
            .next()
            .unwrap()
            .lines()
            .filter_map(|l| {
                let mut parts = l.split('"');
                let key = parts.nth(1)?;
                Some((key, parts.nth(1)?))
            })
            .collect();
        rows.sort_by_key(|(_, t)| &t.as_bytes()[..t.len().min(20)]);
        assert_eq!(
            rows,
            BINDINGS
                .iter()
                .map(|(key, en, _)| (*key, *en))
                .collect::<Vec<_>>()
        );
        assert!(ACTIONS
            .iter()
            .all(|(k, _)| rows.iter().any(|(name, _)| k == name)));
    }
    #[test]
    fn explicit_none_and_original_defaults() {
        let wm = parse(include_str!("../../../WindowMaker/Defaults/WindowMaker.in")).unwrap();
        let mut keys = Shortcuts::from_domains(&wm, &Value::Empty);
        let mut m = ModifiersState {
            alt: true,
            num_lock: true,
            caps_lock: true,
            ..Default::default()
        };
        assert_eq!(keys.lookup(&m, Keysym::m), Some(vec![Miniaturize]));
        for k in [Keysym::F2, Keysym::F4, Keysym::F10] {
            assert_eq!(keys.lookup(&m, k), None);
        }
        assert_eq!(keys.lookup(&m, Keysym::_0), Some(vec![Workspace(9)]));
        m.shift = true;
        assert_eq!(keys.lookup(&m, Keysym::Tab), Some(vec![FocusPrev]));
        assert_eq!(keys.lookup(&m, Keysym::Right), None);
        m.iso_level3_shift = true;
        assert_eq!(keys.lookup(&m, Keysym::Tab), None);
    }
    #[test]
    fn matching_actions_use_keybind_enum_order_and_user_overrides() {
        let wm =
            parse("{RootMenuKey=F12;WindowMenuKey=F8;WindowListKey=F8;ExitKey=None;}").unwrap();
        let user = parse("{RootMenuKey=None;ExitKey=F8;}").unwrap();
        let mut k = Shortcuts::from_domains(&wm, &user);
        assert_eq!(k.lookup(&ModifiersState::default(), Keysym::F12), None);
        assert_eq!(
            k.lookup(&ModifiersState::default(), Keysym::F8),
            Some(vec![WindowMenu, WindowList, Exit])
        );
    }
    #[test]
    fn chain_timeout_cancel_sticky_branch_and_prefix() {
        let wm=parse(r#"{RunKey="F9";CloseKey="F9 c";ShadeKey="F9 s";KeychainCancelKey=Escape;KeychainTimeoutDelay=300;}"#).unwrap();
        let mut k = Shortcuts::from_domains(&wm, &Value::Empty);
        let time = Instant::now();
        let mut press = |ms, key| {
            k.press(
                &ModifiersState::default(),
                key,
                time + Duration::from_millis(ms),
            )
        };
        assert_eq!(press(0, Keysym::F9), Some(vec![]));
        assert_eq!(press(200, Keysym::c), Some(vec![Close]));
        assert_eq!(press(350, Keysym::s), Some(vec![Shade]));
        assert_eq!(press(550, Keysym::Escape), Some(vec![]));
        assert_eq!(press(560, Keysym::s), None);
        assert_eq!(press(650, Keysym::F9), Some(vec![]));
        assert_eq!(press(950, Keysym::s), None);
        assert_eq!(press(1000, Keysym::F9), Some(vec![]));
        assert_eq!(press(1001, Keysym::d), Some(vec![]));
        assert_eq!(press(1002, Keysym::c), None);
    }
    #[test]
    fn shortcut_validation() {
        assert!(same("Ctrl+Mod1+A b", "alt+Control+a B"));
        assert!(!same("None", "None"));
        assert!(valid("None"));
        for value in [
            "",
            "Mod1+",
            "Alt+Mod1+F3",
            "Mod1+\0",
            "Control_L",
            "Ctrl+Alt+BackSpace",
            "Ctrl+FakeKey",
        ] {
            assert!(!valid(value), "{value}");
        }
    }
}
