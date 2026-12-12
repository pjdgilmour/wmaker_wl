//! Command records and the three factory menus from WPrefs.app/Menu.c.
//! No commands are evaluated while loading, editing or saving the menu.
use super::*;

pub const INTERNAL: [(&str, &str, &str); 12] = [
    ("ARRANGE_ICONS", "Arrange Icons", "Organizar ícones"),
    (
        "HIDE_OTHERS",
        "Hide All Windows Except For The Focused One",
        "Ocultar todas as janelas menos a ativa",
    ),
    ("SHOW_ALL", "Show All Windows", "Mostrar todas as janelas"),
    ("EXIT", "Exit Window Maker", "Sair do Window Maker"),
    ("SHUTDOWN", "Exit X Session", "Encerrar sessão X"),
    ("RESTART", "Restart Window Maker", "Reiniciar Window Maker"),
    (
        "RESTART",
        "Start Another Window Manager   : (",
        "Iniciar outro gerenciador de janelas",
    ),
    (
        "SAVE_SESSION",
        "Save Current Session",
        "Salvar sessão atual",
    ),
    (
        "CLEAR_SESSION",
        "Clear Saved Session",
        "Limpar sessão salva",
    ),
    ("REFRESH", "Refresh Screen", "Atualizar tela"),
    (
        "INFO_PANEL",
        "Open Info Panel",
        "Abrir painel de informações",
    ),
    (
        "LEGAL_PANEL",
        "Open Copyright Panel",
        "Abrir painel de direitos autorais",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Exec,
    Internal(usize),
    External,
    Pipe(bool),
    Directory,
    Workspaces,
    Windows,
}
pub struct Info {
    pub kind: Kind,
    pub shortcut: String,
    pub command: String,
    pub directories: String,
    pub checked: bool,
}
impl Info {
    pub fn parse(item: &Value) -> Option<Self> {
        let fields = item.array();
        let (shortcut, args) = match fields.get(1..)? {
            [Value::String(k), Value::String(s), rest @ ..] if k == "SHORTCUT" => {
                (s.to_owned(), rest)
            }
            rest => (String::new(), rest),
        };
        let command = args.first()?.string()?;
        let param = args.get(1).and_then(Value::string);
        let mut data = Self {
            kind: Kind::Exec,
            shortcut,
            command: param.unwrap_or("").into(),
            directories: String::new(),
            checked: false,
        };
        data.kind = match command {
            "EXEC" | "SHEXEC" => Kind::Exec,
            "OPEN_MENU" | "OPEN_PLMENU" => {
                let s = param?.trim_start();
                if let Some(pipe) = s.strip_prefix('|') {
                    data.checked = !pipe.starts_with('|');
                    data.command = pipe.strip_prefix('|').unwrap_or(pipe).trim().into();
                    Kind::Pipe(command == "OPEN_PLMENU")
                } else if command == "OPEN_PLMENU" {
                    return None;
                } else if let Some((dirs, cmd)) = s.split_once("WITH") {
                    data.command = cmd.trim_start().into();
                    data.checked = dirs.starts_with("-noext ");
                    data.directories = dirs.strip_prefix("-noext ").unwrap_or(dirs).trim().into();
                    Kind::Directory
                } else {
                    Kind::External
                }
            }
            "WORKSPACE_MENU" => Kind::Workspaces,
            "WINDOWS_MENU" => Kind::Windows,
            "RESTART" if param.is_some() => Kind::Internal(6),
            s => {
                data.checked = param.is_some();
                Kind::Internal(INTERNAL.iter().position(|v| v.0 == s)?)
            }
        };
        Some(data)
    }
    pub fn build(&self, name: &str) -> Value {
        let mut fields = vec![string(name)];
        if !self.shortcut.trim().is_empty() && matches!(self.kind, Kind::Exec | Kind::Internal(_)) {
            fields.extend([string("SHORTCUT"), string(&self.shortcut)]);
        }
        let (command, arg) = match self.kind {
            Kind::Exec => {
                let shell = self
                    .command
                    .contains(['&', '$', '*', '|', '>', '<', '?', '`', '=', ';']);
                (
                    if shell { "SHEXEC" } else { "EXEC" },
                    Some(self.command.clone()),
                )
            }
            Kind::Internal(index) => (
                INTERNAL[index].0,
                match index {
                    3 | 4 if self.checked => Some("QUICK".into()),
                    6 => Some(self.command.clone()),
                    _ => None,
                },
            ),
            Kind::Pipe(pl) => (
                if pl { "OPEN_PLMENU" } else { "OPEN_MENU" },
                Some(format!(
                    "{} {}",
                    if self.checked { "|" } else { "||" },
                    self.command
                )),
            ),
            Kind::Directory => (
                "OPEN_MENU",
                Some(format!(
                    "{}{} WITH {}",
                    if self.checked { "-noext " } else { "" },
                    self.directories,
                    self.command
                )),
            ),
            Kind::External => ("OPEN_MENU", Some(self.command.clone())),
            Kind::Workspaces => ("WORKSPACE_MENU", None),
            Kind::Windows => ("WINDOWS_MENU", None),
        };
        fields.push(string(command));
        if let Some(arg) = arg {
            fields.push(Value::String(arg));
        }
        Value::Array(fields)
    }
}
pub fn string(s: &str) -> Value {
    Value::String(s.into())
}
fn entry(args: &[&str]) -> Value {
    Value::Array(args.iter().map(|s| string(s)).collect())
}
pub fn pads(pt: bool) -> [Vec<Value>; 3] {
    let tr = |en, br| if pt { br } else { en };
    let items = vec![
        entry(&[tr("Run Program", "Executar programa"), "EXEC", ""]),
        entry(&[tr("Internal Command", "Comando interno"), "ARRANGE_ICONS"]),
        entry(&[tr("Submenu", "Submenu")]),
        entry(&[tr("External Submenu", "Submenu externo"), "OPEN_MENU", ""]),
        entry(&[
            tr("Generated Submenu", "Submenu gerado"),
            "OPEN_MENU",
            "|| ",
        ]),
        entry(&[
            tr("Generated PL Menu", "Menu PL gerado"),
            "OPEN_PLMENU",
            "|| ",
        ]),
        entry(&[
            tr("Directory Contents", "Conteúdo da pasta"),
            "OPEN_MENU",
            " WITH ",
        ]),
        entry(&[tr("Workspace Menu", "Áreas de trabalho"), "WORKSPACE_MENU"]),
        entry(&[tr("Window List Menu", "Lista de janelas"), "WINDOWS_MENU"]),
    ];
    let mut commands: Vec<_> = [
        ("XTerm", "xterm -sb -sl 2000 -bg black -fg white"),
        ("rxvt", "rxvt"),
        ("ETerm", "eterm"),
        (
            tr("Run...", "Executar..."),
            tr(
                "%A(Run,Type command to run)",
                "%A(Executar,Digite o comando para executar)",
            ),
        ),
        ("Firefox", "firefox"),
        ("gimp", "gimp"),
        ("epic", "xterm -e epic"),
        ("ee", "ee"),
        ("xv", "xv"),
        ("Evince", "evince"),
        ("ghostview", "gv"),
    ]
    .into_iter()
    .map(|(t, c)| entry(&[t, "EXEC", c]))
    .collect();
    commands.push(entry(&[
        tr("Exit Window Maker", "Sair do Window Maker"),
        "EXIT",
    ]));
    let mut xterms = vec![string(tr("Assorted XTerms", "XTerms variados"))];
    for (label, opts) in [
        ("Yellow on Blue", "midnightblue -fg yellow"),
        ("White on Black", "black -fg white"),
        ("Black on White", "white -fg black"),
        ("Black on Beige", "'#bbbb99' -fg black"),
        ("White on Green", "'#228822' -fg white"),
        ("White on Olive", "'#335533' -fg white"),
        ("Blue on Blue", "'#112244' -fg '#88aabb'"),
        ("BIG FONTS", "black -fg white -fn 10x20"),
    ] {
        xterms.push(entry(&[
            &format!("XTerm {label}"),
            "EXEC",
            &format!("xterm -sb -sl 2000 -bg {opts}"),
        ]));
    }
    let backgrounds="-noext /opt/kde2/share/wallpapers /usr/share/WindowMaker/Backgrounds $HOME/GNUstep/Library/WindowMaker/Backgrounds WITH wmsetbg -u";
    let menus=vec![
        entry(&["Debian Menu","OPEN_MENU","/etc/GNUstep/Defaults/menu.hook"]),
        entry(&["RedHat Menu","OPEN_MENU","|| wmconfig --output wmaker"]),
        entry(&["Menu Conectiva","OPEN_MENU","|| wmconfig --output wmaker"]),
        entry(&[tr("Themes","Temas"),"OPEN_MENU","-noext /usr/share/WindowMaker/Themes /usr/local/share/WindowMaker/Themes $HOME/GNUstep/Library/WindowMaker/Themes WITH setstyle"]),
        entry(&[tr("Bg Images (scale)","Imagens (escala)"),"OPEN_MENU",&format!("{backgrounds} -s")]),
        entry(&[tr("Bg Images (tile)","Imagens (mosaico)"),"OPEN_MENU",&format!("{backgrounds} -t")]),
        Value::Array(xterms)
    ];
    [items, commands, menus]
}
