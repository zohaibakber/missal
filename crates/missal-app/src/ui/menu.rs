use std::rc::Rc;

use gpui_kit::TestSupportExt as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::{StyledExt as _, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::theme::{ICON, ICON_SM, MENU_ITEM, Palette, RADIUS, RADIUS_LG};
use crate::ui::part::{Part, part};
use crate::ui::{ClickHandler, KeyTone, sized_icon};

type HoverHandler = Rc<dyn Fn(&mut Window, &mut App)>;

pub fn menu_popup() -> Part {
    part(|base, palette| {
        base.v_flex()
            .p(px(4.))
            .min_w(px(128.))
            .rounded(px(RADIUS_LG))
            .bg(palette.raised)
            .text_color(palette.ink)
            .shadow(palette.shadow_lg())
            .font_family(missal_text::UI_FAMILY)
    })
}

pub fn listbox_theme(palette: &Palette) -> missal_text::listbox::ListboxTheme {
    missal_text::listbox::ListboxTheme {
        panel: palette.raised,
        ink: palette.ink,
        ink_muted: palette.ink_muted,
        ink_faint: palette.ink_faint,
        active: palette.hover,
        line: palette.line,
        shadow: palette.shadow_lg(),
        radius: RADIUS_LG,
        row_radius: RADIUS,
    }
}

pub fn menu_separator() -> Part {
    part(|base, palette| {
        base.h(px(1.))
            .my(px(4.))
            .mx(px(-4.))
            .bg(palette.line.opacity(0.5))
    })
}

pub fn menu_group_label() -> Part {
    part(|base, palette| {
        base.h_flex()
            .px(px(8.))
            .py(px(4.))
            .items_center()
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(FontWeight::NORMAL)
            .text_color(palette.ink_muted)
    })
}

pub fn menu_header() -> Part {
    part(|base, palette| {
        base.v_flex()
            .px(px(8.))
            .py(px(6.))
            .min_w_0()
            .text_size(px(14.))
            .line_height(px(20.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(palette.ink)
    })
}

pub fn menu_header_detail() -> Part {
    part(|base, palette| {
        base.text_size(px(12.))
            .line_height(px(16.))
            .font_weight(FontWeight::NORMAL)
            .text_color(palette.ink_muted)
    })
}

pub enum Lead {
    None,
    Icon(IconName),
    Check(bool),
    Element(AnyElement),
}

pub enum Trail {
    None,
    Keys(SharedString),
    Text(SharedString),
    Count(SharedString),
    Chevron,
}

#[derive(IntoElement)]
pub struct MenuItem {
    id: ElementId,
    lead: Lead,
    content: AnyElement,
    trail: Trail,
    highlighted: bool,
    danger: bool,
    disabled: bool,
    rtl: bool,
    on_click: Option<ClickHandler>,
    on_hover: Option<HoverHandler>,
}

pub fn menu_item(id: impl Into<ElementId>, text: impl Into<SharedString>) -> MenuItem {
    let text: SharedString = text.into();
    menu_item_element(id, div().child(text).into_any_element())
}

pub fn menu_item_element(id: impl Into<ElementId>, content: AnyElement) -> MenuItem {
    MenuItem {
        id: id.into(),
        lead: Lead::None,
        content,
        trail: Trail::None,
        highlighted: false,
        danger: false,
        disabled: false,
        rtl: false,
        on_click: None,
        on_hover: None,
    }
}

impl MenuItem {
    pub fn icon(mut self, icon: IconName) -> Self {
        self.lead = Lead::Icon(icon);
        self
    }

    pub fn check(mut self, checked: bool) -> Self {
        self.lead = Lead::Check(checked);
        self
    }

    pub fn lead(mut self, element: impl IntoElement) -> Self {
        self.lead = Lead::Element(element.into_any_element());
        self
    }

    pub fn keys(mut self, keys: impl Into<SharedString>) -> Self {
        self.trail = Trail::Keys(keys.into());
        self
    }

    pub fn trailing_text(mut self, text: impl Into<SharedString>) -> Self {
        self.trail = Trail::Text(text.into());
        self
    }

    pub fn trailing_count(mut self, count: usize) -> Self {
        self.trail = Trail::Count(count.to_string().into());
        self
    }

    pub fn rtl(mut self) -> Self {
        self.rtl = true;
        self
    }

    pub fn submenu(mut self) -> Self {
        self.trail = Trail::Chevron;
        self
    }

    pub fn highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = highlighted;
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn on_hover(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for MenuItem {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = *Palette::get(cx);
        let text = if self.danger {
            palette.danger_text
        } else {
            palette.ink
        };
        let icon_color = text.opacity(0.8);
        let lead: Option<AnyElement> = match self.lead {
            Lead::None => None,
            Lead::Icon(name) => Some(
                div()
                    .mx(px(-2.))
                    .child(sized_icon(name, ICON, icon_color))
                    .into_any_element(),
            ),
            Lead::Check(checked) => Some(
                div()
                    .size(px(ICON))
                    .flex_none()
                    .mx(px(-2.))
                    .when(checked, |this| {
                        this.child(sized_icon(IconName::Check, ICON, palette.ink))
                    })
                    .into_any_element(),
            ),
            Lead::Element(element) => Some(element),
        };
        let trail: Option<AnyElement> = match self.trail {
            Trail::None => None,
            Trail::Keys(keys) => Some(
                div()
                    .ml(px(16.))
                    .child(crate::ui::kbd_group(keys).tone(KeyTone::Bare))
                    .into_any_element(),
            ),
            Trail::Text(value) => Some(
                h_flex()
                    .flex_none()
                    .items_center()
                    .gap(px(4.))
                    .mr(px(-2.))
                    .text_size(px(12.))
                    .text_color(palette.ink_muted)
                    .child(value)
                    .child(sized_icon(
                        IconName::ChevronRight,
                        ICON_SM,
                        palette.ink_faint,
                    ))
                    .into_any_element(),
            ),
            Trail::Count(value) => Some(
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .font_features(crate::ui::tabular())
                    .text_color(palette.ink_faint)
                    .child(value)
                    .into_any_element(),
            ),
            Trail::Chevron => Some(
                div()
                    .mr(px(-2.))
                    .child(sized_icon(
                        IconName::ChevronRight,
                        ICON,
                        palette.ink.opacity(0.8),
                    ))
                    .into_any_element(),
            ),
        };
        let hover = if self.danger {
            palette.danger.opacity(if palette.dark { 0.2 } else { 0.1 })
        } else {
            palette.hover
        };
        let on_click = self.on_click.filter(|_| !self.disabled);
        let on_hover = self.on_hover;
        h_flex()
            .id(self.id)
            .h(px(MENU_ITEM))
            .flex_none()
            .px(px(8.))
            .gap(px(8.))
            .items_center()
            .rounded(px(RADIUS))
            .text_size(px(14.))
            .line_height(px(20.))
            .font_weight(FontWeight::NORMAL)
            .text_color(text)
            .role(gpui_kit::accesskit::Role::MenuItem)
            .when(self.rtl, |this| this.flex_row_reverse())
            .when(self.highlighted, |this| this.bg(hover))
            .when(self.disabled, |this| this.opacity(0.64))
            .when(!self.disabled, |this| this.hover(move |s| s.bg(hover)))
            .when_some(on_hover, |this, handler| {
                this.on_hover(move |hovered, window, cx| {
                    if *hovered {
                        handler(window, cx)
                    }
                })
            })
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    handler(event, window, cx)
                })
            })
            .children(lead)
            .child(div().flex_1().min_w_0().child(self.content))
            .children(trail)
            .test_support()
    }
}
