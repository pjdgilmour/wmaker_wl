//! Order and pictograms follow Initialize() in WPrefs.app/WPrefs.c.
//! A dagger identifies settings saved for the classic session only.
use super::*;
pub type Key = &'static str;
pub type Choices = &'static [&'static str];
pub const BOOL: Choices = &["NO", "YES"];
pub const TIMES: Choices = &["0", "250", "500", "700", "1000"];
const SPEED: Choices = &["ultraslow", "slow", "medium", "fast", "ultrafast"];
const ACTIONS: Choices = &[
    "None",
    "OpenApplicationsMenu",
    "OpenWindowListMenu",
    "SelectWindows",
    "MoveToPrevWorkspace",
    "MoveToNextWorkspace",
    "MoveToPrevWindow",
    "MoveToNextWindow",
];
const WHEEL: Choices = &["None", "SwitchWorkspaces", "SwitchWindows"];
const DISPLAY: Choices = &["corner", "center", "floating", "none"];
pub const CORNER_KEYS: [Key; 4] = ["HotTL", "HotTR", "HotBL", "HotBR"];
pub struct Field {
    pub key: Key,
    pub title: Key,
    pub choices: Choices,
    pub classic: bool,
}
pub struct Page {
    pub title: Key,
    pub icon: Key,
    pub fields: Vec<Field>,
}
macro_rules! icon {
    ($name:literal) => {
        include_str!(concat!("../../../../../WPrefs.app/xpm/", $name, ".xpm"))
    };
}
pub(super) use icon;
pub const PATHS: usize = 5;
pub const MENU: usize = 9;
pub const KEYS: usize = 10;
pub const LOOK: usize = 13;
pub const FONTS: usize = 14;
pub const EXPERT: usize = 15;
pub const START: usize = 16;
pub fn pages(pt: bool) -> Vec<Page> {
    let t = |en, br| if pt { br } else { en };
    macro_rules! page{ ($en:literal,$br:literal,$icon:literal;$(($key:expr,$a:literal,$b:literal,$vals:expr)),*$(,)?)=>{
Page{title:t($en,$br),icon:icon!($icon),fields:vec![$(Field{key:$key,title:t($a,$b),choices:$vals,classic:$a.ends_with('†')}),*]}}}
    let mut pages = vec![
        page!("Window Focus Preferences","Foco das janelas","windowfocus";
("FocusMode","Input focus mode","Modo de foco",&["manual","sloppy"]),
("RaiseDelay","Automatic raise delay","Atraso para elevar (ms)",&["0","10","100","350","800"]),
("IgnoreFocusClick","Ignore the click used to focus","Ignorar clique que dá foco",BOOL),
("AutoFocus","Automatically focus new windows","Focar novas janelas",BOOL),
("ColormapMode","Install colormap †","Mapa de cores †",&["manual","auto"]),
("CirculateRaise","Raise when switching focus","Elevar ao alternar foco",BOOL)),
        page!("Window Handling Preferences","Comportamento das janelas","whandling";
("WindowPlacement","Window placement","Posição inicial",&["auto","random","cascade","center"]),
("EdgeResistance","Edge resistance","Resistência nas bordas",&["0","5","10","15","20","25","30","40","50","60","70","80"]),
("Attraction","Attract to edges","Atrair para as bordas",BOOL),
("NoWindowOverIcons","Keep icons clear †","Não cobrir ícones †",BOOL),
("OpaqueMove","Opaque move †","Movimento opaco †",BOOL),
("OpaqueResize","Opaque resize †","Redimensionar opaco †",BOOL),
("DragMaximizedWindow","Dragging a maximized window †","Arrastar janela maximizada †",&["Move","RestoreGeometry","Unmaximize","NoMove"]),
("NoWindowOverDock","Dock †","Dock †",BOOL),
("OpaqueMoveResizeKeyboard","By keyboard †","Pelo teclado †",BOOL),
("ResizeIncrement","Resize increment †","Incremento †",&["0","1","2","4","8","16","32"]),
("WindowPlaceOrigin","Origin","Origem",&["(0,0)","(64,0)","(0,64)","(64,64)","(128,0)","(0,128)"])),
        page!("Menu Preferences","Preferências dos menus","menuprefs";
("MenuScrollSpeed","Menu scrolling speed †","Velocidade de rolagem †",SPEED),
("AlignSubmenus","Submenu alignment","Alinhar submenus",BOOL),
("WrapMenus","Keep menus on screen †","Manter menus na tela †",BOOL),
("ScrollableMenus","Scroll off-screen menus †","Rolar menus fora da tela †",BOOL),
("ViKeyMenus","Use h/j/k/l keys to select menu options","Usar h/j/k/l para navegar nos menus",BOOL)),
        page!("Icon Preferences","Preferências dos ícones","iconprefs";
("IconPosition","Icon positioning","Posição dos ícones",&["blh","brh","tlh","trh","blv","brv","tlv","trv"]),
("IconSize","Icon size","Tamanho",&["16","24","32","40","48","56","64","72","80","96","112","128","192","256"]),
("AutoArrangeIcons","Auto-arrange icons","Organizar automaticamente",BOOL),
("SingleClickLaunch","Single click activation","Abrir com um clique",BOOL),
("StickyIcons","Omnipresent miniwindows †","Miniaturas onipresentes †",BOOL),
("IconificationStyle","Iconification animation †","Animação ao minimizar †",&["Zoom","Twist","Flip","None"]),
("EnforceIconMargin","Enforce icon margin †","Margem dos ícones †",BOOL),
("MiniwindowPreviewBalloons","Mini-previews †","Prévia †",BOOL),
("MiniPreviewSize","Preview size †","Tamanho da prévia †",&["64","96","128","160","192","224","256"])),
        page!("Miscellaneous Ergonomic Preferences","Ergonomia","ergonomic";
("WorkspaceBorder","Workspace border","Margens da área",&["None","LeftRight","TopBottom","AllDirections"]),
("WorkspaceBorderSize","Border size (px)","Tamanho da margem (px)",&["0","1","2","3","4","5"]),
("MoveDisplay","Position display †","Mostrar posição †",DISPLAY),
("ResizeDisplay","Size display †","Mostrar tamanho †",&["corner","center","floating","line","none"]),
("WindowTitleBalloons","Window title balloons †","Dicas nos títulos †",BOOL),
("MiniwindowTitleBalloons","Miniwindow balloons †","Dicas nas miniaturas †",BOOL),
("AppIconBalloons","Application balloons †","Dicas nos ícones †",BOOL),
("HelpBalloons","Internal help †","Ajuda interna †",BOOL),
("DoNotMakeAppIconsBounce","Disable icon bounce †","Desativar saltos dos ícones †",BOOL),
("BounceAppIconsWhenUrgent","Bounce on urgency †","Saltar em alertas †",BOOL),
("RaiseAppIconsWhenBouncing","Raise bouncing icons †","Elevar ícones ao saltar †",BOOL)),
        page!("Search Path Configuration","Caminhos de busca","paths";
("IconPath","Icon Search Paths","Ícones",&[]),("PixmapPath","Pixmap Search Paths","Imagens",&[])),
        page!("Dock Preferences","Dock e Clip","dockclipdrawersection";
("DisableDock","Disable Dock","Desativar o Dock",BOOL),
("DisableClip","Disable Clip","Desativar o Clip",BOOL),
("DisableDrawers","Disable drawers †","Desativar gavetas †",BOOL),
("ClipAutoexpandDelay","Before auto-expansion †","Antes de expandir †",&["0","100","250","600","1000"]),
("ClipAutocollapseDelay","Before auto-collapse †","Antes de recolher †",&["0","100","250","600","1000"]),
("ClipAutoraiseDelay","Before auto-raising †","Antes de elevar †",&["0","100","250","600","1000"]),
("ClipAutolowerDelay","Before auto-lowering †","Antes de baixar †",&["0","100","250","600","1000"])),
        page!("Workspace Preferences","Áreas de trabalho","workspace";
("CycleWorkspaces","Cycle workspaces","Alternar áreas em ciclo",BOOL),
("AdvanceToNewWorkspace","Create new workspaces","Criar novas áreas",BOOL),
("DontLinkWorkspaces","Do not switch while dragging †","Não trocar ao arrastar †",BOOL),
("WorkspaceNameDisplayPosition","Workspace name position †","Posição do nome da área †",&["none","center","top","bottom","topleft","topright","bottomleft","bottomright"])),
        page!("Other Configurations","Outras configurações","configs";
("SmoothWorkspaceBack","Smooth backgrounds","Suavizar imagens de fundo",BOOL),
("DisableAnimations","Disable animations †","Desativar animações †",BOOL),
("Superfluous","Extra effects †","Efeitos adicionais †",BOOL),
("IconSlideSpeed","Icon slide speed †","Velocidade dos ícones †",SPEED),
("ShadeSpeed","Window shading speed †","Velocidade ao enrolar †",SPEED),
("DisableDithering","Disable dithering †","Desativar pontilhado †",BOOL),
("ColormapSize","Colormap size †","Tamanho do mapa de cores †",&["2","3","4","5","6"]),
("NewStyle","Titlebar style †","Estilo da barra de título †",&["old","new","next"])),
        page!("Applications Menu Definition","Menu de aplicativos","menus";),
        page!("Keyboard Shortcut Preferences","Atalhos de teclado","keyshortcuts";),
        page!("Hot Corner Shortcut Preferences","Cantos ativos","hotcorners";
("HotCorners","Enable hot corners","Ativar cantos",BOOL),
("HotCornerDelay","Hot corner delay","Atraso (ms)",TIMES),
("HotCornerEdge","Hot corner edge","Tamanho (px)",&["2","3","4","5","6","7","8","9","10"]),
("HotTL","Top left","Superior esquerdo",&[]),("HotTR","Top right","Superior direito",&[]),("HotBL","Bottom left","Inferior esquerdo",&[]),("HotBR","Bottom right","Inferior direito",&[])),
        page!("Mouse Preferences","Preferências do mouse","mousesettings";
("DoubleClickTime","Double-click delay","Duplo clique (ms)",&["170","245","320","395","470"]),
("DisableWSMouseActions","Disable mouse actions","Desativar ações do mouse",BOOL),
("MouseLeftButtonAction","Left button","Botão esquerdo",ACTIONS),
("MouseMiddleButtonAction","Middle button","Botão do meio",ACTIONS),
("MouseRightButtonAction","Right button","Botão direito",ACTIONS),
("MouseBackwardButtonAction","Back button","Voltar",ACTIONS),
("MouseForwardButtonAction","Forward button","Avançar",ACTIONS),
("MouseWheelAction","Mouse wheel","Roda do mouse",WHEEL),
("MouseWheelTiltAction","Wheel tilt","Roda horizontal",WHEEL),
("ModifierKey","Mouse grab modifier †","Modificador do mouse †",&["Mod1","Mod2","Mod3","Mod4","Mod5","Control","Shift"])),
        page!("Appearance Preferences","Aparência","appearance";
(scale::KEY,"Display scale (HiDPI)","Escala da tela (HiDPI)",scale::CHOICES),
("FTitleBack","Titlebar of Focused Window","Barra da janela ativa",&[]),
("UTitleBack","Titlebar of Unfocused Windows","Barra das janelas inativas",&[]),
("PTitleBack","Titlebar of Focused Window's Owner","Barra da janela mãe da ativa",&[]),
("ResizebarBack","Window Resizebar","Barra de redimensionamento",&[]),
("MenuTitleBack","Titlebar of Menus","Barra de título dos menus",&[]),
("MenuTextBack","Menu Items","Itens do menu",&[]),
("IconBack","Icon Background","Fundo do ícone",&[]),
("WorkspaceBack","Workspace Background","Fundo da área de trabalho",&[]),
("FTitleColor","Focused Window Title","Título da janela ativa",&[]),
("UTitleColor","Unfocused Window Title","Título da janela inativa",&[]),
("PTitleColor","Owner of Focused Window Title","Título da janela mãe da ativa",&[]),
("MenuTitleColor","Menu Title","Título do menu",&[]),
("MenuTextColor","Menu Item Text","Texto do item de menu",&[]),
("MenuDisabledColor","Disabled Menu Item Text","Texto do item desativado",&[]),
("HighlightColor","Menu Highlight Color","Fundo da seleção",&[]),
("HighlightTextColor","Highlighted Menu Text Color","Texto da seleção",&[]),
("FrameFocusedBorderColor","Focused Window Border Color","Borda da janela ativa",&[]),
("FrameBorderColor","Window Border Color","Borda da janela",&[]),
("FrameSelectedBorderColor","Selected Window Border Color","Borda da janela selecionada",&[]),
("IconTitleColor","Miniwindow Title","Título da miniatura",&[]),
("IconTitleBack","Miniwindow Title Back","Fundo do título da miniatura",&[]),
("ClipTitleColor","Clip Title","Título do Clip",&[]),
("CClipTitleColor","Collapsed Clip Title","Título do Clip recolhido",&[]),
("MenuStyle","Menu Style","Estilo do menu",&["normal","singletexture","flat"]),
("TitleJustify","Title Alignment","Alinhamento",&["left","center","right"])),
        page!("Font Configuration","Configuração das fontes","fonts";),
        page!("Expert User Preferences","Opções avançadas","expert";
("MoveHalfMaximizedWindowsBetweenScreens","Allow moving half-maximized windows between screens †","Mover janelas semimaximizadas entre telas †",BOOL),
("MouseWheelFocus","Allow windows to take focus using the mouse wheel","Permitir que janelas recebam foco com a roda do mouse",BOOL),
("AlternativeHalfMaximized","Alternative transitions for half-maximized windows †","Transições alternativas para janelas semimaximizadas †",BOOL),
("HotplugMonitor","Automatically enable or disable connected monitors †","Ativar e desativar monitores ao conectá-los ou removê-los †",BOOL),
("SaveSessionOnExit","Save session on exit","Salvar sessão ao sair",BOOL),
("CloseRootMenuByLeftOrRightMouseClick","Close root menu on left or right click outside †","Fechar menu ao clicar fora com o botão esquerdo ou direito †",BOOL),
("CycleAllWorkspaces","Cycle all windows from all workspaces","Alternar entre janelas de todas as áreas de trabalho",BOOL),
("CycleActiveHeadOnly","Cycle windows only on the active head","Alternar janelas apenas no monitor ativo",BOOL),
("DisableMiniwindows","Disable miniwindows (icons for minimized windows)","Desativar miniaturas de janelas minimizadas",BOOL),
("DontConfirmKill","Disable confirmation panel for the Kill command †","Encerrar sem confirmação †",BOOL),
("DisableBlinking","Disable blinking of selected icons","Desativar animação de seleção dos ícones",BOOL),
("SnapCornerDetect","Distance to corner (px)","Distância até o canto (px)",&[]),
("SnapEdgeDetect","Distance to edge (px)","Distância até a borda (px)",&[]),
("NoXSetStuff","Do not use xset †","Não alterar parâmetros do X com xset †",BOOL),
("DbClickFullScreen","Double click on titlebar to maximize or restore","Maximizar ou restaurar com duplo clique no título",BOOL),
("EnableWorkspacePager","Enable workspace pager †","Ativar paginador de áreas de trabalho †",BOOL),
("HighlightActiveApp","Highlight the icon of the active application †","Destacar o ícone do aplicativo ativo †",BOOL),
("IgnoreGtkHints","Ignore decoration hints for GTK applications †","Ignorar sugestões de decoração de aplicativos GTK †",BOOL),
("CycleIgnoreMinimized","Ignore minimized windows when cycling","Ignorar janelas minimizadas ao alternar",BOOL),
("KeepDockOnPrimaryHead","Keep Dock on primary display †","Manter Dock na tela principal †",BOOL),
("PointerWithHalfMaxWindows","Move pointer with half-maximized windows †","Mover ponteiro com janelas semimaximizadas †",BOOL),
("OpenTransientOnOwnerWorkspace","Open dialogs on their owner's workspace †","Abrir diálogos na área da janela mãe †",BOOL),
("WindowListAppIcons","Show application icons in window list †","Mostrar ícones de aplicativos na lista de janelas †",BOOL),
("SwitchPanelImages","Show switch panel when cycling windows †","Mostrar painel ao alternar janelas †",BOOL),
("ShowClipTitle","Show workspace title on Clip","Mostrar nome da área de trabalho no Clip",BOOL),
("AntialiasedText","Smooth font edges (requires restart) †","Suavizar contornos das fontes ao reiniciar †",BOOL),
("WindowSnapping","Snap windows to edges or corners by dragging","Encaixar janelas nas bordas e cantos ao arrastar",BOOL),
("SnapToTopMaximizesFullscreen","Snap to the top to maximize","Maximizar ao encaixar no topo",BOOL),
("UseSaveUnders","Use SaveUnder for frames, icons and menus †","Usar SaveUnder nas molduras, ícones e menus †",BOOL),
("WrapAppiconsInDock","Wrap Dock icons around screen edges †","Contornar as bordas da tela com os ícones do Dock †",BOOL)),
    ];
    pages[KEYS].fields = shortcuts::BINDINGS
        .iter()
        .map(|&(key, a, b)| Field {
            key,
            title: t(a, b),
            choices: &[],
            classic: !shortcuts::native(key),
        })
        .collect();
    pages
}
