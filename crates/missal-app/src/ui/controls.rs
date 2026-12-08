use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::{Button as BaseButton, Checkbox as BaseCheckbox, Switch as BaseSwitch, Tab};
use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, FontWeight, InteractiveElement,
    Interactivity, IntoElement, KeyDownEvent, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, StyleRefinement, Styled, Window, px,
};

use crate::theme::{
    CHECKBOX, ICON_SM, ICON_XS, Palette, RADIUS_CHIP, RADIUS_LG, SEGMENTED_TRACK, SIDEBAR_ITEM,
};
use crate::ui::part::{Part, part, underlay};
use crate::ui::{ClickHandler, sized_icon, tooltip};

#[derive(IntoElement)]
pub struct Themed<T: IntoElement + Styled + 'static> {
    inner: T,
    theme: fn(T, &Palette) -> T,
}

impl<T: IntoElement + Styled + 'static> Themed<T> {
    fn new(inner: T, theme: fn(T, &Palette) -> T) -> Self {
        Themed { inner, theme }
    }

    fn map(self, f: impl FnOnce(T) -> T) -> Self {
        Themed {
            inner: f(self.inner),
            theme: self.theme,
        }
    }
}

impl<T: IntoElement + Styled + 'static> RenderOnce for Themed<T> {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = *Palette::get(cx);
        let theme = self.theme;
        underlay(self.inner, |inner| theme(inner, &palette))
    }
}

impl<T: IntoElement + Styled + 'static> Styled for Themed<T> {
    fn style(&mut self) -> &mut StyleRefinement {
        self.inner.style()
    }
}

impl<T: IntoElement + Styled + ParentElement + 'static> ParentElement for Themed<T> {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.inner.extend(elements)
    }
}

impl<T: IntoElement + Styled + InteractiveElement + 'static> InteractiveElement for Themed<T> {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.inner.interactivity()
    }
}

impl<T: IntoElement + Styled + StatefulInteractiveElement + 'static> StatefulInteractiveElement
    for Themed<T>
{
}

pub type Checkbox = Themed<BaseCheckbox>;

pub fn checkbox(id: impl Into<ElementId>, checked: bool) -> Checkbox {
    Themed::new(
        checkbox_base(id)
            .checked(checked)
            .when(checked, |this| this.child(mark(IconName::Check))),
        |checkbox, palette| checkbox_theme(checkbox, palette, false),
    )
}

pub fn checkbox_mixed(id: impl Into<ElementId>) -> Checkbox {
    Themed::new(
        checkbox_base(id).child(mark(IconName::Minus)),
        |checkbox, palette| checkbox_theme(checkbox, palette, true),
    )
}

fn checkbox_base(id: impl Into<ElementId>) -> BaseCheckbox {
    BaseCheckbox::new(id)
        .flex_none()
        .size(px(CHECKBOX))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(RADIUS_CHIP))
        .border_1()
        .cursor_pointer()
}

fn checkbox_theme(checkbox: BaseCheckbox, palette: &Palette, filled: bool) -> BaseCheckbox {
    let palette = *palette;
    let focus = palette.focus_ring();
    let checkbox = if filled {
        checkbox.border_color(palette.action).bg(palette.action)
    } else {
        checkbox
            .border_color(palette.line_input)
            .bg(if palette.dark {
                palette.line_input.opacity(0.3)
            } else {
                palette.surface
            })
            .shadow(palette.elevation_xs())
    };
    checkbox
        .focus_visible(move |style| style.shadow(focus))
        .styles(|styles| {
            styles
                .checked(|style| {
                    style
                        .bg(palette.action)
                        .border_color(palette.action)
                        .shadow(Vec::new())
                })
                .disabled(|style| style.opacity(0.64))
        })
}

impl Checkbox {
    pub fn accessibility_label(self, label: impl Into<SharedString>) -> Self {
        let label = label.into();
        self.map(|checkbox| checkbox.accessibility_label(label))
    }

    pub fn tab_stop(self, tab_stop: bool) -> Self {
        self.map(|checkbox| checkbox.tab_stop(tab_stop))
    }

    pub fn disabled(self, disabled: bool) -> Self {
        self.map(|checkbox| checkbox.disabled(disabled))
    }
}

pub const HIT_TARGET: f32 = 24.;

pub fn hit_target(id: impl Into<ElementId>, visual: f32) -> gpui_kit::Stateful<gpui_kit::Div> {
    let bleed = ((HIT_TARGET - visual) / 2.).max(0.);
    gpui_kit::div()
        .id(id)
        .flex_none()
        .size(px(visual.max(HIT_TARGET)))
        .m(px(-bleed))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation()
        })
}

fn mark(icon: IconName) -> Part {
    part(move |base, palette| {
        base.flex()
            .items_center()
            .justify_center()
            .child(sized_icon(icon, ICON_XS, palette.on_action))
    })
}

fn switch_thumb(checked: bool) -> Part {
    part(move |base, palette| {
        let fill = match (palette.dark, checked) {
            (false, _) => palette.surface,
            (true, true) => palette.on_action,
            (true, false) => palette.ink,
        };
        base.size(px(THUMB))
            .rounded_full()
            .bg(fill)
            .shadow(palette.elevation_sm())
    })
}

pub type Switch = Themed<BaseSwitch>;

const THUMB: f32 = 16.;

pub fn switch(id: impl Into<ElementId>, checked: bool) -> Switch {
    Themed::new(
        BaseSwitch::new(id)
            .checked(checked)
            .flex_none()
            .h(px(THUMB + 4.))
            .w(px(THUMB * 2.))
            .p(px(2.))
            .flex()
            .items_center()
            .when(checked, |this| this.justify_end())
            .rounded_full()
            .cursor_pointer()
            .child(switch_thumb(checked)),
        |switch, palette| {
            let palette = *palette;
            let focus = palette.focus_ring();
            switch
                .bg(palette.line_input.opacity(0.9))
                .focus_visible(move |style| style.shadow(focus))
                .styles(|styles| {
                    styles
                        .checked(|style| style.bg(palette.action))
                        .disabled(|style| style.opacity(0.64))
                })
        },
    )
}

impl Switch {
    pub fn accessibility_label(self, label: impl Into<SharedString>) -> Self {
        let label = label.into();
        self.map(|switch| switch.accessibility_label(label))
    }

    pub fn disabled(self, disabled: bool) -> Self {
        self.map(|switch| switch.disabled(disabled))
    }
}

pub fn tab_list() -> Part {
    part(|base, palette| {
        base.h_flex()
            .flex_none()
            .h(px(SEGMENTED_TRACK))
            .p(px(3.))
            .items_center()
            .rounded(px(RADIUS_LG))
            .bg(palette.hover)
    })
}

pub type TabItem = Themed<Tab>;

pub fn tab(id: impl Into<ElementId>, selected: bool) -> TabItem {
    Themed::new(
        Tab::new(id)
            .selected(selected)
            .h_full()
            .px(px(6.))
            .gap(px(6.))
            .items_center()
            .rounded(px(RADIUS_LG))
            .text_size(px(14.))
            .line_height(px(20.))
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .cursor_pointer(),
        |tab, palette| {
            let palette = *palette;
            let muted = if palette.dark {
                palette.ink_muted
            } else {
                palette.ink.opacity(0.6)
            };
            let focus = palette.focus_ring();
            let active = if palette.dark {
                palette.line_input.opacity(0.3)
            } else {
                palette.surface
            };
            let ink = palette.ink;
            tab.text_color(muted)
                .hover(move |style| style.text_color(ink))
                .focus_visible(move |style| style.shadow(focus))
                .styles(|styles| {
                    styles
                        .selected(|style| style.bg(active).text_color(palette.ink))
                        .disabled(|style| style.opacity(0.64))
                })
        },
    )
}

pub struct SegmentItem {
    pub id: ElementId,
    pub label: SharedString,
    pub on_select: ClickHandler,
}

impl SegmentItem {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on_select: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> SegmentItem {
        SegmentItem {
            id: id.into(),
            label: label.into(),
            on_select: Rc::new(on_select),
        }
    }
}

pub fn roving_focus(
    id: impl Into<ElementId>,
    count: usize,
    window: &mut Window,
    cx: &mut App,
) -> Rc<[FocusHandle]> {
    let state = window.use_keyed_state(id, cx, |_, _| Vec::<FocusHandle>::new());
    state.update(cx, |handles, cx| {
        while handles.len() < count {
            handles.push(cx.focus_handle());
        }
        handles.truncate(count);
    });
    state.read(cx).as_slice().into()
}

pub fn roving_step(event: &KeyDownEvent, current: usize, count: usize) -> Option<usize> {
    if count == 0 || event.keystroke.modifiers.modified() {
        return None;
    }
    let last = count - 1;
    match event.keystroke.key.as_str() {
        "right" | "down" => Some((current + 1).min(last)),
        "left" | "up" => Some(current.saturating_sub(1)),
        "home" => Some(0),
        "end" => Some(last),
        _ => None,
    }
}

pub fn keyboard_click() -> ClickEvent {
    ClickEvent::Keyboard(gpui_kit::KeyboardClickEvent {
        button: gpui_kit::KeyboardButton::Enter,
        bounds: gpui_kit::Bounds::default(),
    })
}

#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    items: Vec<SegmentItem>,
    selected: usize,
    manual: bool,
}

pub fn segmented(id: impl Into<ElementId>, items: Vec<SegmentItem>, selected: usize) -> Segmented {
    Segmented {
        id: id.into(),
        items,
        selected,
        manual: false,
    }
}

impl Segmented {
    pub fn manual(mut self) -> Self {
        self.manual = true;
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let count = self.items.len();
        let selected = self.selected.min(count.saturating_sub(1));
        let handles = roving_focus(self.id, count, window, cx);
        let handlers: Vec<ClickHandler> = self
            .items
            .iter()
            .map(|item| item.on_select.clone())
            .collect();
        let keys = handles.clone();
        let manual = self.manual;
        let stop = handles
            .iter()
            .position(|handle| handle.is_focused(window))
            .unwrap_or(selected);
        tab_list()
            .on_key_down(move |event, window, cx| {
                let current = keys
                    .iter()
                    .position(|handle| handle.is_focused(window))
                    .unwrap_or(selected);
                let Some(next) = roving_step(event, current, count) else {
                    return;
                };
                cx.stop_propagation();
                if next != current && !manual {
                    handlers[next](&keyboard_click(), window, cx);
                }
                window.focus(&keys[next], cx);
            })
            .children(self.items.into_iter().enumerate().map(|(index, item)| {
                let handler = item.on_select.clone();
                tab(item.id, index == selected)
                    .track_focus(&handles[index].clone().tab_stop(index == stop))
                    .on_click(move |event, window, cx| handler(event, window, cx))
                    .child(item.label)
            }))
    }
}

pub struct IconSegment {
    pub id: ElementId,
    pub icon: IconName,
    pub label: SharedString,
    pub on_select: ClickHandler,
}

pub fn icon_segmented(items: Vec<IconSegment>, selected: usize, palette: &Palette) -> Part {
    let (active, idle) = (palette.ink, palette.ink_muted);
    tab_list().children(items.into_iter().enumerate().map(move |(index, item)| {
        let handler = item.on_select;
        let chosen = index == selected;
        let name = item.label.clone();
        tab(item.id, chosen)
            .map(move |tab| tab.accessibility_label(name))
            .flex()
            .justify_center()
            .w(px(30.))
            .px_0()
            .tooltip(tooltip(item.label, None))
            .tooltip_show_delay(crate::ui::tooltip_delay())
            .on_click(move |event, window, cx| handler(event, window, cx))
            .child(sized_icon(
                item.icon,
                ICON_SM,
                if chosen { active } else { idle },
            ))
    }))
}

pub type SidebarMenuButton = Themed<BaseButton>;

pub fn sidebar_menu_button(id: impl Into<ElementId>, active: bool) -> SidebarMenuButton {
    Themed::new(
        BaseButton::new(id)
            .selected(active)
            .w_full()
            .h(px(SIDEBAR_ITEM))
            .px(px(10.))
            .gap(px(8.))
            .justify_start()
            .rounded(px(RADIUS_LG))
            .text_size(px(14.))
            .line_height(px(20.))
            .overflow_hidden()
            .cursor_pointer(),
        |button, palette| {
            let palette = *palette;
            let hover = palette.sidebar_hover;
            let focus = palette.focus_ring();
            button
                .text_color(palette.sidebar_ink)
                .hover(move |style| style.bg(hover).text_color(palette.ink))
                .active(move |style| style.bg(hover).text_color(palette.ink))
                .focus_visible(move |style| style.shadow(focus))
                .styles(|styles| {
                    styles.selected(|style| {
                        style
                            .bg(palette.sidebar_active)
                            .text_color(palette.ink)
                            .font_weight(FontWeight::MEDIUM)
                    })
                })
        },
    )
}
