use gpui_kit::component::ActiveTheme;
use gpui_kit::{App, BoxShadow, Global, Hsla, point, px};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditorTheme {
    pub surface: Hsla,
    pub raised: Hsla,
    pub canvas: Hsla,
    pub paper: Hsla,
    pub ink: Hsla,
    pub ink_muted: Hsla,
    pub ink_faint: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,
    pub input: Hsla,
    pub ring: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    pub accent: Hsla,
    pub field_wash: Hsla,
    pub notice: Hsla,
    pub notice_text: Hsla,
    pub notice_wash: Hsla,
    pub selection: Hsla,
    pub find_match: Hsla,
    pub find_current: Hsla,
    pub shadow: Hsla,
    pub page: PageColors,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageColors {
    pub ink: Hsla,
    pub accent: Hsla,
    pub field_wash: Hsla,
    pub notice: Hsla,
    pub notice_text: Hsla,
    pub notice_wash: Hsla,
    pub selection: Hsla,
    pub find_match: Hsla,
    pub find_current: Hsla,
}

impl Global for EditorTheme {}

impl EditorTheme {
    pub fn get(cx: &App) -> EditorTheme {
        if let Some(theme) = cx.try_global::<EditorTheme>() {
            return *theme;
        }
        let theme = cx.theme();
        EditorTheme {
            surface: theme.background,
            raised: theme.popover,
            canvas: theme.muted,
            paper: gpui_kit::white(),
            ink: theme.foreground,
            ink_muted: theme.muted_foreground,
            ink_faint: theme.muted_foreground,
            line: theme.border,
            line_strong: theme.input,
            input: theme.input,
            ring: theme.ring,
            hover: theme.accent,
            pressed: theme.secondary_active,
            accent: theme.ring,
            field_wash: theme.ring.opacity(0.1),
            notice: theme.warning,
            notice_text: theme.warning,
            notice_wash: theme.warning.opacity(0.15),
            selection: theme.selection,
            find_match: gpui_kit::yellow().opacity(0.35),
            find_current: theme.warning.opacity(0.5),
            shadow: gpui_kit::black().opacity(0.05),
            page: PageColors {
                ink: theme.foreground,
                accent: theme.ring,
                field_wash: theme.ring.opacity(0.1),
                notice: theme.warning,
                notice_text: theme.warning,
                notice_wash: theme.warning.opacity(0.15),
                selection: theme.selection,
                find_match: gpui_kit::yellow().opacity(0.35),
                find_current: theme.warning.opacity(0.5),
            },
        }
    }

    pub fn install(self, cx: &mut App) {
        cx.set_global(self);
    }

    pub fn paper_shadows(&self) -> [BoxShadow; 2] {
        [
            BoxShadow {
                color: self.line,
                offset: point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: px(1.),
                inset: false,
            },
            BoxShadow {
                color: self.shadow,
                offset: point(px(0.), px(1.)),
                blur_radius: px(2.),
                spread_radius: px(0.),
                inset: false,
            },
        ]
    }

    pub fn bar_shadows(&self) -> [BoxShadow; 3] {
        [
            BoxShadow {
                color: self.line,
                offset: point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: px(1.),
                inset: false,
            },
            BoxShadow {
                color: self.shadow,
                offset: point(px(0.), px(10.)),
                blur_radius: px(15.),
                spread_radius: px(-3.),
                inset: false,
            },
            BoxShadow {
                color: self.shadow,
                offset: point(px(0.), px(4.)),
                blur_radius: px(6.),
                spread_radius: px(-4.),
                inset: false,
            },
        ]
    }
}
