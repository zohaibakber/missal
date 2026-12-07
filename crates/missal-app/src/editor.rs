use gpui_kit::{App, AppContext, Entity, Global, Window};
use missal_editor::{Editor, EditorTheme, PageColors};

use crate::theme::Palette;

struct SharedEditor(Entity<Editor>);

impl Global for SharedEditor {}

pub fn shared(window: &mut Window, cx: &mut App) -> Entity<Editor> {
    if let Some(shared) = cx.try_global::<SharedEditor>() {
        let editor = shared.0.clone();
        editor.update(cx, |editor, cx| editor.reset(cx));
        return editor;
    }
    let editor = cx.new(|cx| Editor::new(window, cx));
    cx.set_global(SharedEditor(editor.clone()));
    editor
}

pub fn focus(editor: &Entity<Editor>, window: &mut Window, cx: &mut App) {
    let handle = editor.read(cx).focus_handle_ref().clone();
    window.focus(&handle, cx);
}

pub fn install(cx: &mut App) {
    missal_editor::init(cx);
    sync_theme(cx);
    cx.observe_global::<Palette>(sync_theme).detach();
}

fn sync_theme(cx: &mut App) {
    let Some(palette) = cx.try_global::<Palette>().copied() else {
        return;
    };
    EditorTheme {
        surface: palette.surface,
        raised: palette.raised,
        canvas: palette.sunken,
        paper: gpui_kit::white(),
        ink: palette.ink,
        ink_muted: palette.ink_muted,
        ink_faint: palette.ink_faint,
        line: palette.line,
        line_strong: palette.line_strong,
        input: palette.line_input,
        ring: palette.ring,
        hover: palette.hover,
        pressed: palette.pressed,
        accent: palette.accent,
        field_wash: palette.field_wash,
        notice: palette.notice,
        notice_text: palette.notice_text,
        notice_wash: palette.notice_wash,
        selection: palette
            .accent
            .opacity(if palette.dark { 0.36 } else { 0.22 }),
        find_match: crate::theme::hex_alpha(0xfacc15, if palette.dark { 0.3 } else { 0.42 }),
        find_current: crate::theme::hex_alpha(0xf97316, if palette.dark { 0.55 } else { 0.5 }),
        shadow: gpui_kit::black().opacity(if palette.dark { 0.48 } else { 0.06 }),
        page: page_colors(&crate::theme::Palette::light()),
    }
    .install(cx);
}

fn page_colors(light: &Palette) -> PageColors {
    PageColors {
        ink: light.ink,
        accent: light.accent,
        field_wash: light.field_wash,
        notice: light.notice,
        notice_text: light.notice_text,
        notice_wash: light.notice_wash,
        selection: light.accent.opacity(0.22),
        find_match: crate::theme::hex_alpha(0xfacc15, 0.42),
        find_current: crate::theme::hex_alpha(0xf97316, 0.5),
    }
}
