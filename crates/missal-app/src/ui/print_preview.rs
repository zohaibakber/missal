use crate::ui::ScrollArea as _;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, AppContext, Bounds, Context, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, Global, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, Render, ScrollHandle, SharedString, Size, StatefulInteractiveElement, Styled,
    Subscription, TestSupportExt as _, Window, canvas, div, point, px,
};
use missal_core::{DisplayMode, Document, FieldCatalog, FirDocumentId, FirId, FirValues};
use missal_page::Page;
use missal_page::paint::{PagePaint, paint_page};
use missal_page::pdf::{PdfOptions, write_pages};
use missal_text::{
    Align, Attr, AttributedText, Direction, FontFamily, LineHeight, TextInput, TextInputEvent,
    TextStyle, to_rgba,
};

use crate::packet::{LaidOut, PacketJob, distinct_empty};
use crate::printing::{self, Handoff};
use crate::shortcuts::*;
use crate::state::{Models, PrintTarget, ToastKind, db, show_toast, toast_success};
use crate::theme::{CHECKBOX, ICON_SM, ICON_XS, Palette, RADIUS, RADIUS_PAPER};
use crate::ui::popup_menu::{Dismissed, MenuContent, MenuEntry, Placement, PopupList};
use crate::ui::titlebar::{HeaderContent, HeaderSource};
use crate::ui::toast::ToastSpec;
use crate::ui::{
    UrRole, button, checkbox, empty_state, hit_target, icon_button, isolate_urdu, primary_sm,
    sized_icon, skeleton_bar, tabular, ur_inline, ur_label,
};
use missal_core::digit_value;

const PANEL_WIDTH: f32 = crate::theme::RAIL_WIDTH;
const FOOTER_HEIGHT: f32 = 36.0;
const FLOAT_INSET: f32 = 12.0;
const PAD_TOP: f32 = 20.0;
const PAD_BOTTOM: f32 = PAD_TOP + FOOTER_HEIGHT + FLOAT_INSET;
const FIT_PAGE_MARGIN: f32 = PAD_TOP + PAD_BOTTOM + 20.0;
const FIT_WIDTH_MARGIN: f32 = 24.0;
const GAP: f32 = 24.0;
const PAGE_LABEL: f32 = 16.0;
const FIT_MIN: f32 = 0.1;
const ZOOM_STEPS: [u16; 6] = [50, 75, 100, 125, 150, 200];
const MENU_STEPS: [u16; 5] = [50, 75, 100, 125, 150];
const LAYING_OUT_DELAY: Duration = Duration::from_millis(150);

#[derive(Clone)]
pub enum PreviewDocument {
    Content(Arc<Document>),
    Stored(FirDocumentId),
}

#[derive(Clone)]
pub struct PrintRequest {
    pub title: String,
    pub note: Option<String>,
    pub export_name: String,
    pub catalog: Arc<FieldCatalog>,
    pub values: Option<Arc<FirValues>>,
    pub mode: DisplayMode,
    pub documents: Vec<PreviewDocument>,
}

pub type HandOff = Rc<dyn Fn(&Path, &mut App) -> Handoff>;

#[derive(Clone)]
pub struct PrintHandler(pub HandOff);

impl Global for PrintHandler {}

#[derive(Default)]
pub struct PrintChoices(HashMap<FirId, HashSet<FirDocumentId>>);

impl Global for PrintChoices {}

pub fn excluded_documents(fir: FirId, cx: &App) -> HashSet<FirDocumentId> {
    cx.try_global::<PrintChoices>()
        .and_then(|choices| choices.0.get(&fir).cloned())
        .unwrap_or_default()
}

fn set_excluded(fir: FirId, excluded: HashSet<FirDocumentId>, cx: &mut App) {
    cx.default_global::<PrintChoices>().0.insert(fir, excluded);
}

pub struct PendingFill(pub FirId);

impl Global for PendingFill {}

pub fn take_fill_request(fir: FirId, cx: &mut App) -> bool {
    let pending = cx
        .try_global::<PendingFill>()
        .is_some_and(|pending| pending.0 == fir);
    if pending {
        cx.remove_global::<PendingFill>();
    }
    pending
}

pub enum PrintSource {
    Request {
        request: Box<PrintRequest>,
        target: Option<PrintTarget>,
        live: Option<FirDocumentId>,
    },
    Target(PrintTarget),
}

pub enum PrintEvent {
    Close,
    FillIn(FirId),
}

impl EventEmitter<PrintEvent> for PrintPreview {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zoom {
    Fit,
    FitWidth,
    Percent(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    Exporting,
    Printing,
}

#[derive(Clone)]
struct DocEntry {
    id: Option<FirDocumentId>,
    title: SharedString,
    source: PreviewDocument,
    included: bool,
}

struct Plan {
    fir: Option<FirId>,
    title: String,
    note: Option<String>,
    export_name: String,
    catalog: Arc<FieldCatalog>,
    values: Option<Arc<FirValues>>,
    mode: DisplayMode,
    docs: Vec<DocEntry>,
}

struct Ready {
    pages: Vec<Page>,
    ranges: Vec<Range<usize>>,
    empty: Vec<Vec<String>>,
}

enum State {
    Loading,
    Ready(Ready),
    Failed(String),
}

pub struct PrintPreview {
    documents_scroll: gpui_kit::ScrollHandle,
    target: Option<PrintTarget>,
    source: Option<PrintSource>,
    plan: Option<Plan>,
    request: PrintRequest,
    focus: FocusHandle,
    state: State,
    attempt: u64,
    zoom: Zoom,
    scroll: ScrollHandle,
    viewport: Size<Pixels>,
    current: usize,
    selected_doc: usize,
    page_input: Entity<TextInput>,
    page_editing: bool,
    busy: Option<Busy>,
    confirm_empty: bool,
    show_skeleton: bool,
    menu: Option<Entity<PopupList>>,
    zoom_bounds: Rc<std::cell::Cell<Bounds<Pixels>>>,
    _subscriptions: Vec<Subscription>,
}

impl PrintPreview {
    pub fn new(request: PrintRequest, window: &mut Window, cx: &mut Context<Self>) -> PrintPreview {
        Self::from_source(
            PrintSource::Request {
                request: Box::new(request),
                target: None,
                live: None,
            },
            window,
            cx,
        )
    }

    pub fn from_source(
        source: PrintSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PrintPreview {
        let page_input = cx.new(|cx| {
            TextInput::new(window, cx)
                .bare()
                .direction(Direction::Ltr)
                .align(Align::Center)
                .text_size(13.)
                .line_height(LineHeight::Px(20.))
                .default_text("1".to_owned())
        });
        let subscriptions = vec![cx.subscribe_in(
            &page_input,
            window,
            |this, input, event: &TextInputEvent, window, cx| match event {
                TextInputEvent::Change => {
                    let text = input.read(cx).text().to_owned();
                    let digits: String = text
                        .chars()
                        .filter_map(digit_value)
                        .filter_map(|digit| char::from_digit(digit, 10))
                        .take(5)
                        .collect();
                    if digits != text {
                        input.update(cx, |input, cx| input.set_text(digits, cx));
                    }
                }
                TextInputEvent::Submit => {
                    let target = input.read(cx).text().parse::<usize>().ok();
                    if let Some(target) =
                        target.filter(|target| (1..=this.page_count()).contains(target))
                    {
                        this.go_to_page(target, cx);
                    }
                    this.page_editing = false;
                    this.sync_page_input(cx);
                    window.focus(&this.focus, cx);
                }
                TextInputEvent::Focus => {
                    this.page_editing = true;
                    cx.notify();
                }
                TextInputEvent::Blur => {
                    this.page_editing = false;
                    this.sync_page_input(cx);
                    cx.notify();
                }
            },
        )];
        let target = match &source {
            PrintSource::Target(target) => Some(*target),
            PrintSource::Request {
                request, target, ..
            } => target.or_else(|| {
                request
                    .values
                    .as_ref()
                    .map(|values| PrintTarget::Fir(values.fir.id))
            }),
        };
        let mut viewport = window.viewport_size();
        let sidebar = if Models::get(cx).prefs.read(cx).read().sidebar_hidden {
            px(0.)
        } else {
            px(crate::theme::SIDEBAR_WIDTH + 1.0)
        };
        viewport.width -= px(PANEL_WIDTH + 1.0) + sidebar;
        viewport.height -= px(crate::theme::HEADER_HEIGHT);
        let mut preview = PrintPreview {
            documents_scroll: gpui_kit::ScrollHandle::new(),
            target,
            source: Some(source),
            plan: None,
            request: PrintRequest {
                title: String::new(),
                note: None,
                export_name: String::new(),
                catalog: Arc::new(FieldCatalog::default()),
                values: None,
                mode: DisplayMode::Labels,
                documents: Vec::new(),
            },
            focus: cx.focus_handle(),
            state: State::Loading,
            attempt: 0,
            zoom: Zoom::Fit,
            scroll: ScrollHandle::new(),
            viewport,
            current: 1,
            selected_doc: 0,
            page_input,
            page_editing: false,
            busy: None,
            confirm_empty: false,
            show_skeleton: false,
            menu: None,
            zoom_bounds: Rc::new(std::cell::Cell::new(Bounds::default())),
            _subscriptions: subscriptions,
        };
        preview.start(window, cx);
        preview
    }

    pub fn target(&self) -> Option<PrintTarget> {
        self.target
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    pub fn is_dirty(&self, _: &App) -> bool {
        false
    }

    pub fn is_ready(&self) -> bool {
        matches!(self.state, State::Ready(_))
    }

    pub fn failure(&self) -> Option<&str> {
        match &self.state {
            State::Failed(message) => Some(message),
            _ => None,
        }
    }

    fn visible_pages(&self) -> Vec<usize> {
        let (State::Ready(ready), Some(plan)) = (&self.state, &self.plan) else {
            return Vec::new();
        };
        plan.docs
            .iter()
            .zip(&ready.ranges)
            .filter(|(doc, _)| doc.included)
            .flat_map(|(_, range)| range.clone())
            .collect()
    }

    pub fn page_count(&self) -> usize {
        match (&self.state, &self.plan) {
            (State::Ready(ready), Some(plan)) => plan
                .docs
                .iter()
                .zip(&ready.ranges)
                .filter(|(doc, _)| doc.included)
                .map(|(_, range)| range.len())
                .sum(),
            _ => 0,
        }
    }

    pub fn document_count(&self) -> usize {
        self.plan.as_ref().map_or(0, |plan| {
            plan.docs.iter().filter(|doc| doc.included).count()
        })
    }

    pub fn document_pages(&self) -> Vec<usize> {
        match &self.state {
            State::Ready(ready) => ready.ranges.iter().map(|range| range.len()).collect(),
            _ => Vec::new(),
        }
    }

    pub fn empty_fields(&self) -> Vec<String> {
        let (State::Ready(ready), Some(plan)) = (&self.state, &self.plan) else {
            return Vec::new();
        };
        distinct_empty(
            plan.docs
                .iter()
                .zip(&ready.empty)
                .filter(|(doc, _)| doc.included)
                .map(|(_, empty)| empty),
        )
    }

    pub fn zoom(&self) -> Zoom {
        self.zoom
    }

    pub fn zoom_percent(&self) -> u16 {
        (self.scale() * 100.0).round() as u16
    }

    pub fn request(&self) -> &PrintRequest {
        &self.request
    }

    pub fn busy(&self) -> Option<Busy> {
        self.busy
    }

    fn plural(count: usize, one: &str, many: &str) -> String {
        format!("{count} {}", if count == 1 { one } else { many })
    }

    pub fn summary(&self) -> String {
        let documents = Self::plural(self.document_count(), "document", "documents");
        if self.is_ready() {
            format!(
                "{documents} · {}",
                Self::plural(self.page_count(), "page", "pages")
            )
        } else {
            documents
        }
    }

    pub fn description(&self) -> String {
        let mut parts = vec![self.request.title.clone()];
        if let Some(note) = &self.request.note {
            parts.push(note.clone());
        }
        parts.push(self.summary());
        parts.join(" · ")
    }

    fn rebuild_request(&mut self) {
        let Some(plan) = &self.plan else {
            return;
        };
        self.request = PrintRequest {
            title: plan.title.clone(),
            note: plan.note.clone(),
            export_name: plan.export_name.clone(),
            catalog: plan.catalog.clone(),
            values: plan.values.clone(),
            mode: plan.mode,
            documents: plan
                .docs
                .iter()
                .filter(|doc| doc.included)
                .map(|doc| doc.source.clone())
                .collect(),
        };
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.attempt += 1;
        let attempt = self.attempt;
        self.state = State::Loading;
        self.show_skeleton = false;
        self.current = 1;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LAYING_OUT_DELAY).await;
            this.update(cx, |this, cx| {
                if this.attempt == attempt {
                    this.show_skeleton = true;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        let catalog = Models::get(cx).catalog.read(cx).field_catalog();
        let source = self.source.take();
        let fetch: PlanFetch = match (self.plan.take(), source) {
            (Some(plan), _) => PlanFetch::Ready(Box::new(plan)),
            (_, Some(source)) => fetch_plan(source, catalog, cx),
            (None, None) => PlanFetch::Ready(Box::new(Plan {
                fir: None,
                title: String::new(),
                note: None,
                export_name: String::new(),
                catalog,
                values: None,
                mode: DisplayMode::Labels,
                docs: Vec::new(),
            })),
        };
        cx.spawn_in(window, async move |this, cx| {
            let plan = match fetch {
                PlanFetch::Ready(plan) => Ok(*plan),
                PlanFetch::Pending(reply) => reply.await,
            };
            let mut plan = match plan {
                Ok(plan) => plan,
                Err(message) => {
                    this.update(cx, |this, cx| {
                        if this.attempt == attempt {
                            this.state = State::Failed(message);
                            cx.notify();
                        }
                    })
                    .ok();
                    return;
                }
            };
            let stored: Vec<FirDocumentId> = plan
                .docs
                .iter()
                .filter_map(|doc| match doc.source {
                    PreviewDocument::Stored(id) => Some(id),
                    PreviewDocument::Content(_) => None,
                })
                .collect();
            let fetched = if stored.is_empty() {
                Ok(Vec::new())
            } else {
                let reply = this
                    .update(cx, |_, cx| {
                        db(cx).run(move |store| store.fir_documents_by_id(&stored))
                    })
                    .ok();
                match reply {
                    Some(reply) => reply.await.map_err(|error| error.message()),
                    None => return,
                }
            };
            let outcome: Result<LaidOut, String> = match fetched {
                Err(message) => Err(message),
                Ok(records) => {
                    let mut by_id: HashMap<FirDocumentId, Document> = records
                        .into_iter()
                        .map(|record| (record.id, record.document))
                        .collect();
                    let mut documents = Vec::with_capacity(plan.docs.len());
                    let mut missing = false;
                    for doc in &plan.docs {
                        match &doc.source {
                            PreviewDocument::Content(document) => documents.push(document.clone()),
                            PreviewDocument::Stored(id) => match by_id.remove(id) {
                                Some(document) => documents.push(Arc::new(document)),
                                None => missing = true,
                            },
                        }
                    }
                    if missing {
                        Err(
                            "A document to print could not be found. It may have been removed."
                                .to_owned(),
                        )
                    } else {
                        let job = PacketJob {
                            catalog: plan.catalog.clone(),
                            values: plan.values.clone(),
                            mode: plan.mode,
                            documents,
                        };
                        Ok(cx
                            .background_executor()
                            .spawn(async move { job.lay_out() })
                            .await)
                    }
                }
            };
            this.update_in(cx, |this, _, cx| {
                if this.attempt != attempt {
                    return;
                }
                if plan.docs.iter().all(|doc| !doc.included) {
                    for doc in &mut plan.docs {
                        doc.included = true;
                    }
                }
                this.plan = Some(plan);
                this.rebuild_request();
                this.state = match outcome {
                    Ok(laid) => State::Ready(Ready {
                        pages: laid.pages,
                        ranges: laid.ranges,
                        empty: laid.empty,
                    }),
                    Err(message) => State::Failed(message),
                };
                this.current = 1;
                this.sync_page_input(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn retry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.state, State::Failed(_)) {
            if self.plan.is_none()
                && self.source.is_none()
                && let Some(target) = self.target
            {
                self.source = Some(PrintSource::Target(target));
            }
            self.start(window, cx);
        }
    }

    pub fn set_included(&mut self, index: usize, included: bool, cx: &mut Context<Self>) {
        let Some(plan) = self.plan.as_mut() else {
            return;
        };
        let Some(doc) = plan.docs.get_mut(index) else {
            return;
        };
        if doc.included == included {
            return;
        }
        doc.included = included;
        self.selected_doc = index;
        if let Some(fir) = plan.fir {
            let excluded = plan
                .docs
                .iter()
                .filter(|doc| !doc.included)
                .filter_map(|doc| doc.id)
                .collect();
            set_excluded(fir, excluded, cx);
        }
        self.rebuild_request();
        let count = self.page_count();
        self.current = self.current.clamp(1, count.max(1));
        self.set_scroll_top(0.);
        self.current = 1;
        self.sync_page_input(cx);
        cx.notify();
    }

    pub fn toggle_included(&mut self, index: usize, cx: &mut Context<Self>) {
        let included = self
            .plan
            .as_ref()
            .and_then(|plan| plan.docs.get(index))
            .is_some_and(|doc| doc.included);
        self.set_included(index, !included, cx);
    }

    pub fn show_document(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected_doc = index;
        let (State::Ready(ready), Some(plan)) = (&self.state, &self.plan) else {
            return;
        };
        if !plan.docs.get(index).is_some_and(|doc| doc.included) {
            cx.notify();
            return;
        }
        let first = ready.ranges[index].start;
        if let Some(position) = self.visible_pages().iter().position(|page| *page == first) {
            self.go_to_page(position + 1, cx);
        }
    }

    pub fn move_document(&mut self, delta: isize, cx: &mut Context<Self>) {
        let index = self.selected_doc;
        let Some(plan) = self.plan.as_mut() else {
            return;
        };
        let target = index as isize + delta;
        if target < 0 || target as usize >= plan.docs.len() || plan.fir.is_none() {
            return;
        }
        let target = target as usize;
        plan.docs.swap(index, target);
        if let State::Ready(ready) = &mut self.state {
            ready.ranges.swap(index, target);
            ready.empty.swap(index, target);
        }
        self.selected_doc = target;
        let fir = plan.fir;
        let order: Vec<FirDocumentId> = plan.docs.iter().filter_map(|doc| doc.id).collect();
        self.rebuild_request();
        if let State::Ready(_) = self.state {
            self.reorder_pages(cx);
        }
        if let Some(fir) = fir {
            let reply = db(cx).run(move |store| store.reorder_fir_documents(fir, &order));
            cx.spawn(async move |_, _| {
                reply.await.ok();
            })
            .detach();
        }
        cx.notify();
    }

    fn reorder_pages(&mut self, cx: &mut Context<Self>) {
        let State::Ready(ready) = &mut self.state else {
            return;
        };
        let mut pages = Vec::with_capacity(ready.pages.len());
        let mut ranges = Vec::with_capacity(ready.ranges.len());
        for range in &ready.ranges {
            let start = pages.len();
            pages.extend(ready.pages[range.clone()].iter().cloned());
            ranges.push(start..pages.len());
        }
        ready.pages = pages;
        ready.ranges = ranges;
        self.sync_page_input(cx);
    }

    pub fn fill_in(&mut self, cx: &mut Context<Self>) {
        if let Some(fir) = self.plan.as_ref().and_then(|plan| plan.fir) {
            cx.set_global(PendingFill(fir));
            cx.emit(PrintEvent::FillIn(fir));
        }
    }

    fn widest(&self) -> f32 {
        match &self.state {
            State::Ready(ready) => ready
                .pages
                .iter()
                .map(|page| page.size.width)
                .fold(1.0, f32::max),
            _ => 1.0,
        }
    }

    fn tallest(&self) -> f32 {
        match &self.state {
            State::Ready(ready) => ready
                .pages
                .iter()
                .map(|page| page.size.height)
                .fold(1.0, f32::max),
            _ => 1.0,
        }
    }

    fn fit_width_scale(&self) -> f32 {
        let available = f32::from(self.viewport.width) - FIT_WIDTH_MARGIN * 2.0;
        (available / self.widest()).clamp(FIT_MIN, 4.0)
    }

    fn fit_page_scale(&self) -> f32 {
        let height = f32::from(self.viewport.height) - FIT_PAGE_MARGIN;
        (height / self.tallest())
            .min(self.fit_width_scale())
            .clamp(FIT_MIN, 4.0)
    }

    fn scale(&self) -> f32 {
        match self.zoom {
            Zoom::Fit => self.fit_page_scale(),
            Zoom::FitWidth => self.fit_width_scale(),
            Zoom::Percent(percent) => f32::from(percent) / 100.0,
        }
    }

    fn layout(&self, scale: f32) -> (Vec<f32>, f32) {
        let State::Ready(ready) = &self.state else {
            return (Vec::new(), 0.0);
        };
        let visible = self.visible_pages();
        let mut tops = Vec::with_capacity(visible.len());
        let mut cursor = PAD_TOP;
        for index in &visible {
            tops.push(cursor);
            cursor += ready.pages[*index].size.height * scale + GAP;
        }
        (tops, cursor - GAP + PAD_BOTTOM)
    }

    fn scroll_top(&self) -> f32 {
        -f32::from(self.scroll.offset().y)
    }

    fn page_at_probe(&self) -> usize {
        let State::Ready(ready) = &self.state else {
            return 1;
        };
        let visible = self.visible_pages();
        let scale = self.scale();
        let (tops, _) = self.layout(scale);
        let probe = self.scroll_top() + f32::from(self.viewport.height) / 3.0;
        visible
            .iter()
            .zip(&tops)
            .position(|(page, top)| top + ready.pages[*page].size.height * scale >= probe)
            .map_or(visible.len().max(1), |index| index + 1)
    }

    fn observe(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        let mut changed = false;
        if self.viewport != bounds.size {
            self.viewport = bounds.size;
            changed = true;
        }
        let current = self.page_at_probe();
        if current != self.current {
            self.current = current;
            self.sync_page_input(cx);
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    fn sync_page_input(&mut self, cx: &mut Context<Self>) {
        if self.page_editing {
            return;
        }
        let shown = self.current.to_string();
        self.page_input.update(cx, |input, cx| {
            if input.text() != shown {
                input.set_text(shown, cx);
            }
        });
    }

    fn set_scroll_top(&mut self, top: f32) {
        let offset = self.scroll.offset();
        self.scroll.set_offset(point(offset.x, px(-top.max(0.0))));
    }

    pub fn go_to_page(&mut self, page: usize, cx: &mut Context<Self>) {
        let count = self.page_count();
        if count == 0 {
            return;
        }
        let page = page.clamp(1, count);
        let (tops, _) = self.layout(self.scale());
        self.set_scroll_top(tops[page - 1] - PAD_TOP);
        self.current = page;
        self.sync_page_input(cx);
        cx.notify();
    }

    pub fn step_page(&mut self, delta: isize, cx: &mut Context<Self>) {
        let target = (self.current as isize + delta).max(1) as usize;
        self.go_to_page(target, cx);
    }

    pub fn set_zoom(&mut self, zoom: Zoom, cx: &mut Context<Self>) {
        let (_, before) = self.layout(self.scale());
        let fraction = if before > 0.0 {
            self.scroll_top() / before
        } else {
            0.0
        };
        self.zoom = zoom;
        let (_, after) = self.layout(self.scale());
        self.set_scroll_top(fraction * after);
        cx.notify();
    }

    pub fn step_zoom(&mut self, direction: i32, cx: &mut Context<Self>) {
        let percent = self.zoom_percent();
        let next = if direction > 0 {
            ZOOM_STEPS.iter().copied().find(|step| *step > percent)
        } else {
            ZOOM_STEPS
                .iter()
                .rev()
                .copied()
                .find(|step| *step < percent)
        };
        if let Some(next) = next {
            self.set_zoom(Zoom::Percent(next), cx);
        }
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        cx.emit(PrintEvent::Close);
    }

    fn selected_pages(&self) -> Option<Vec<Page>> {
        let State::Ready(ready) = &self.state else {
            return None;
        };
        let pages: Vec<Page> = self
            .visible_pages()
            .into_iter()
            .map(|index| ready.pages[index].clone())
            .collect();
        (!pages.is_empty()).then_some(pages)
    }

    pub fn export_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        let Some(pages) = self.selected_pages() else {
            return;
        };
        let title = self.request.export_name.clone();
        let name = printing::file_name_for(&title);
        let directory = export_directory();
        let chosen = cx.prompt_for_new_path(&directory, Some(&name));
        self.busy = Some(Busy::Exporting);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(path))) => Some(path),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(error)) => {
                    this.update_in(cx, |this, window, cx| {
                        this.busy = None;
                        show_toast(
                            window,
                            cx,
                            ToastSpec::new(
                                ToastKind::Error,
                                format!("Couldn’t open the save dialog ({error})"),
                            ),
                        );
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            let Some(path) = path else {
                this.update(cx, |this, cx| {
                    this.busy = None;
                    cx.notify();
                })
                .ok();
                return;
            };
            let path = with_pdf_extension(path);
            let written = cx
                .background_executor()
                .spawn({
                    let path = path.clone();
                    let title = title.clone();
                    async move {
                        let options = PdfOptions {
                            title: Some(title),
                            compress: true,
                        };
                        let (bytes, _) = write_pages(&pages, &options);
                        std::fs::write(&path, bytes)
                    }
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.busy = None;
                match written {
                    Ok(()) => {
                        let shown = path
                            .file_name()
                            .map_or_default(|name| name.to_string_lossy().into_owned());
                        let reveal = path.clone();
                        show_toast(
                            window,
                            cx,
                            ToastSpec::new(ToastKind::Success, format!("Saved {shown}"))
                                .action("Show in folder", move |_, cx| cx.reveal_path(&reveal)),
                        );
                    }
                    Err(error) => {
                        let retry = cx.entity().downgrade();
                        show_toast(
                            window,
                            cx,
                            ToastSpec::new(
                                ToastKind::Error,
                                format!("Couldn’t save the PDF ({error})"),
                            )
                            .action("Retry", move |window, cx| {
                                retry
                                    .update(cx, |this, cx| this.export_pdf(window, cx))
                                    .ok();
                            }),
                        )
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        let fir = self.plan.as_ref().and_then(|plan| plan.fir).is_some();
        if fir && !self.confirm_empty && !self.empty_fields().is_empty() {
            self.confirm_empty = true;
            cx.notify();
            return;
        }
        self.confirm_empty = false;
        let Some(pages) = self.selected_pages() else {
            return;
        };
        let title = self.request.export_name.clone();
        let handler = cx.try_global::<PrintHandler>().cloned();
        let custom = handler.is_some();
        self.busy = Some(Busy::Printing);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let spooled = cx
                .background_executor()
                .spawn({
                    let title = title.clone();
                    async move {
                        let options = PdfOptions {
                            title: Some(title.clone()),
                            compress: true,
                        };
                        let (bytes, _) = write_pages(&pages, &options);
                        let path = printing::spool(
                            &printing::spool_directory(),
                            &title,
                            &bytes,
                            SystemTime::now(),
                        )?;
                        let launched = if custom {
                            None
                        } else {
                            printing::launch_viewer(&path)
                        };
                        Ok::<_, std::io::Error>((path, launched))
                    }
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.busy = None;
                match spooled {
                    Ok((path, launched)) => {
                        let handoff = match (&handler, launched) {
                            (Some(handler), _) => (handler.0)(&path, cx),
                            (None, Some(handoff)) => handoff,
                            (None, None) => printing::open_default(&path, cx),
                        };
                        match handoff {
                            Handoff::PrintDialog => toast_success(window, cx, handoff.message()),
                            Handoff::DefaultViewer => {
                                crate::state::toast_info(window, cx, handoff.message());
                            }
                        }
                        this.close(cx);
                    }
                    Err(error) => {
                        let retry = cx.entity().downgrade();
                        show_toast(
                            window,
                            cx,
                            ToastSpec::new(
                                ToastKind::Error,
                                format!("Couldn’t prepare the print job ({error})"),
                            )
                            .action("Retry", move |window, cx| {
                                retry.update(cx, |this, cx| this.print(window, cx)).ok();
                            }),
                        );
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open_zoom_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let current = self.zoom;
        let mut rows = MenuContent::new();
        let options = [
            (Zoom::Fit, "Fit page".to_owned()),
            (Zoom::FitWidth, "Fit width".to_owned()),
        ]
        .into_iter()
        .chain(
            MENU_STEPS
                .iter()
                .map(|step| (Zoom::Percent(*step), format!("{step}%"))),
        );
        for (option, text) in options {
            let weak = weak.clone();
            rows = rows.item(
                MenuEntry::new(
                    SharedString::from(format!("zoom-{}", text.to_lowercase().replace(' ', "-"))),
                    text,
                    move |_, cx| {
                        weak.update(cx, |this, cx| this.set_zoom(option, cx)).ok();
                    },
                )
                .check(option == current),
            );
        }
        let bounds = self.zoom_bounds.get();
        let menu = PopupList::open(
            "zoom-menu",
            rows,
            Placement {
                position: point(bounds.right(), bounds.top() - px(4.)),
                anchor: Anchor::BottomRight,
                width: 160.,
            },
            window,
            cx,
        );
        cx.subscribe_in(&menu, window, |this, _, _: &Dismissed, window, cx| {
            if this.menu.take().is_some() {
                window.focus(&this.focus, cx);
                cx.notify();
            }
        })
        .detach();
        self.menu = Some(menu);
        cx.notify();
    }

    fn warning(&self, palette: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let empty = self.empty_fields();
        let first = empty.first()?;
        let count = empty.len();
        let title: String = if count == 1 {
            "1 field is empty".to_owned()
        } else {
            format!("{count} fields are empty")
        };
        let lead = "They print as their names, for example ";
        let name = isolate_urdu(first);
        let text = format!("{lead}{name}.");
        let base = TextStyle::interface(13.).with_color(to_rgba(palette.ink_muted));
        let rich = AttributedText::new(text, base)
            .with(
                lead.len()..lead.len() + name.len(),
                Attr::Family(FontFamily::Document),
            )
            .with(lead.len()..lead.len() + name.len(), Attr::Size(14.))
            .with(
                lead.len()..lead.len() + name.len(),
                Attr::Color(to_rgba(palette.ink)),
            );
        let fill = self.plan.as_ref().and_then(|plan| plan.fir).is_some();
        let confirm = self.confirm_empty;
        Some(
            v_flex()
                .id("print-warning")
                .test_support()
                .flex_none()
                .m(px(12.))
                .p(px(12.))
                .gap(px(10.))
                .rounded(px(crate::theme::RADIUS_XL))
                .border_1()
                .border_color(if confirm {
                    palette.notice
                } else {
                    palette.line
                })
                .bg(palette.surface)
                .shadow(palette.shadow_xs())
                .child(
                    h_flex()
                        .gap(px(10.))
                        .items_start()
                        .child(
                            div()
                                .flex_none()
                                .size(px(28.))
                                .rounded(px(RADIUS))
                                .bg(palette.notice_wash)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(sized_icon(
                                    IconName::TriangleAlert,
                                    ICON_SM,
                                    palette.notice_text,
                                )),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .line_height(px(18.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.ink)
                                        .child(title),
                                )
                                .child(
                                    missal_text::Label::rich(rich)
                                        .ltr()
                                        .align(Align::Left)
                                        .leading(LineHeight::Px(18.)),
                                ),
                        ),
                )
                .when(confirm, |this| {
                    this.child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .text_color(palette.ink)
                            .child("Print with the names showing?"),
                    )
                })
                .when(fill, |this| {
                    this.child(
                        h_flex()
                            .gap(px(8.))
                            .child(
                                button("print-fill-in", "Fill them in")
                                    .when(confirm, |button| button.primary())
                                    .when(!confirm, |button| button.outline())
                                    .sm()
                                    .icon(IconName::Pencil)
                                    .on_click(cx.listener(|this, _, _, cx| this.fill_in(cx))),
                            )
                            .when(confirm, |this| {
                                this.child(
                                    button("print-anyway", "Print anyway")
                                        .ghost()
                                        .sm()
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.print(window, cx)
                                        })),
                                )
                            }),
                    )
                })
                .into_any_element(),
        )
    }

    fn set_all_included(&mut self, included: bool, cx: &mut Context<Self>) {
        let count = self.plan.as_ref().map_or(0, |plan| plan.docs.len());
        for index in 0..count {
            self.set_included(index, included, cx);
        }
    }

    fn panel(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let palette = *palette;
        let current_doc = self.current_document();
        let ranges: Vec<usize> = self.document_pages();
        let docs: Vec<DocEntry> = self.plan.as_ref().map_or_default(|plan| plan.docs.clone());
        let warning = self.warning(&palette, cx);
        let failed = matches!(self.state, State::Failed(_));
        let total = docs.len();
        let included = docs.iter().filter(|doc| doc.included).count();
        let rows = docs.into_iter().enumerate().map(|(index, doc)| {
            let pages = ranges.get(index).copied();
            let on = current_doc == Some(index);
            let latin = !doc
                .title
                .chars()
                .any(|c| ('\u{0600}'..='\u{06FF}').contains(&c));
            let title = if latin {
                missal_text::label(doc.title.clone())
                    .ltr()
                    .align(missal_text::Align::Right)
                    .text_size(px(14.))
                    .truncate()
            } else {
                ur_label(doc.title.clone(), UrRole::Body).truncate()
            };
            let lead = if failed {
                div()
                    .size(px(16.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(sized_icon(
                        IconName::TriangleAlert,
                        ICON_SM,
                        palette.ink_faint,
                    ))
                    .into_any_element()
            } else {
                hit_target(("print-include-hit", index), CHECKBOX)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_included(index, cx)
                    }))
                    .child(
                        checkbox(("print-include", index), doc.included)
                            .accessibility_label(SharedString::from(format!("Print {}", doc.title)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_included(index, cx)
                            })),
                    )
                    .into_any_element()
            };
            h_flex()
                .id(("print-doc", index))
                .test_support()
                .flex_none()
                .h(px(40.))
                .mx(px(8.))
                .px(px(8.))
                .gap(px(8.))
                .flex_row_reverse()
                .items_center()
                .rounded(px(crate::theme::RADIUS_LG))
                .when(!failed, |this| this.cursor_pointer())
                .when(on, |this| this.bg(palette.hover))
                .when(!on, |this| this.hover(move |style| style.bg(palette.hover)))
                .when(!failed, |this| {
                    this.on_click(cx.listener(move |this, _, _, cx| this.show_document(index, cx)))
                })
                .child(lead)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(if doc.included && !failed {
                            palette.ink
                        } else {
                            palette.ink_faint
                        })
                        .child(title),
                )
                .children(pages.filter(|_| doc.included).map(|pages| {
                    div()
                        .flex_none()
                        .px(px(6.))
                        .h(px(20.))
                        .flex()
                        .items_center()
                        .rounded(px(crate::theme::RADIUS_SM))
                        .bg(palette.hover)
                        .text_size(px(12.))
                        .text_color(palette.ink_muted)
                        .font_features(tabular())
                        .child(Self::plural(pages, "page", "pages"))
                }))
        });
        let header = h_flex()
            .flex_none()
            .h(px(44.))
            .mx(px(8.))
            .px(px(8.))
            .gap(px(8.))
            .flex_row_reverse()
            .items_center()
            .when(!failed && total > 0, |this| {
                let toggle = if included == total {
                    checkbox("print-include-all", true)
                } else if included == 0 {
                    checkbox("print-include-all", false)
                } else {
                    crate::ui::checkbox_mixed("print-include-all")
                };
                this.child(
                    hit_target("print-include-all-hit", CHECKBOX)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_all_included(included < total, cx)
                        }))
                        .child(toggle.accessibility_label("Print every document").on_click(
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.set_all_included(included < total, cx)
                            }),
                        )),
                )
            })
            .child(div().flex_1())
            .child(
                h_flex()
                    .gap(px(6.))
                    .items_center()
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.ink)
                            .child("Documents"),
                    )
                    .when(total > 0, |this| {
                        this.child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.ink_faint)
                                .font_features(tabular())
                                .child(format!("{included} of {total}")),
                        )
                    }),
            );
        v_flex()
            .id("print-panel")
            .w(px(PANEL_WIDTH))
            .flex_none()
            .h_full()
            .child(header)
            .child(
                v_flex()
                    .id("print-documents")
                    .flex_1()
                    .min_h_0()
                    .gap(px(2.))
                    .children(rows)
                    .scroll_area_y(&self.documents_scroll),
            )
            .children(warning)
            .into_any_element()
    }

    fn current_document(&self) -> Option<usize> {
        let (State::Ready(ready), Some(_)) = (&self.state, &self.plan) else {
            return None;
        };
        let visible = self.visible_pages();
        let page = *visible.get(self.current.checked_sub(1)?)?;
        ready.ranges.iter().position(|range| range.contains(&page))
    }

    fn pages_area(&mut self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let palette = *palette;
        match &self.state {
            State::Loading => {
                let scale = (f32::from(self.viewport.height) - FIT_PAGE_MARGIN) / 1123.0;
                v_flex()
                    .size_full()
                    .items_center()
                    .pt(px(PAD_TOP))
                    .when(self.show_skeleton, |this| {
                        this.child(
                            v_flex()
                                .id("print-skeleton")
                                .w(px(794. * scale))
                                .h(px(1123. * scale))
                                .rounded(px(RADIUS_PAPER))
                                .bg(palette.surface)
                                .shadow(palette.paper_shadow())
                                .p(px(48. * scale))
                                .gap(px(14.))
                                .items_end()
                                .child(skeleton_bar(160., 12.))
                                .child(skeleton_bar(260., 12.))
                                .child(skeleton_bar(220., 12.))
                                .child(skeleton_bar(300., 12.)),
                        )
                    })
                    .into_any_element()
            }
            State::Failed(message) => {
                empty_state(
                    IconName::TriangleAlert,
                    "Couldn’t prepare the preview",
                    Some(message.clone().into()),
                    Some(
                        h_flex()
                            .gap(px(8.))
                            .child(
                                button("preview-back", "Go back")
                                    .primary()
                                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                            )
                            .child(button("preview-retry", "Try again").outline().on_click(
                                cx.listener(|this, _, window, cx| this.retry(window, cx)),
                            ))
                            .into_any_element(),
                    ),
                )
                .into_any_element()
            }
            State::Ready(_) if self.document_count() == 0 => empty_state(
                IconName::Printer,
                "Nothing to print",
                Some("Tick a document on the left to print it.".into()),
                None,
            )
            .into_any_element(),
            State::Ready(ready) => {
                let scale = self.scale();
                let frames: Vec<AnyElement> = self
                    .visible_pages()
                    .into_iter()
                    .enumerate()
                    .map(|(position, index)| {
                        let page = ready.pages[index].clone();
                        let width = page.size.width * scale;
                        let height = page.size.height * scale;
                        div()
                            .id(("preview-page", position))
                            .test_support()
                            .relative()
                            .flex_none()
                            .w(px(width))
                            .h(px(height))
                            .rounded(px(RADIUS_PAPER))
                            .bg(gpui_kit::white())
                            .shadow(palette.paper_shadow())
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .bottom(px(-(PAGE_LABEL + 2.)))
                                    .h(px(PAGE_LABEL))
                                    .flex()
                                    .justify_center()
                                    .text_size(px(11.))
                                    .line_height(px(PAGE_LABEL))
                                    .text_color(palette.ink_faint)
                                    .font_features(tabular())
                                    .child((position + 1).to_string()),
                            )
                            .child(
                                canvas(
                                    |_, _, _| (),
                                    move |bounds, _, window, cx| {
                                        if window.content_mask().bounds.intersects(&bounds) {
                                            paint_page(
                                                &page,
                                                bounds.origin,
                                                &PagePaint::print(scale),
                                                window,
                                                cx,
                                            );
                                        }
                                    },
                                )
                                .size_full(),
                            )
                            .into_any_element()
                    })
                    .collect();
                div()
                    .id("preview-scroll")
                    .size_full()
                    .relative()
                    .flex()
                    .items_start()
                    .track_scroll(&self.scroll)
                    .overflow_scroll()
                    .child(
                        v_flex()
                            .flex_none()
                            .min_w_full()
                            .items_center()
                            .gap(px(GAP))
                            .px(px(FIT_WIDTH_MARGIN))
                            .pt(px(PAD_TOP))
                            .pb(px(PAD_BOTTOM))
                            .children(frames),
                    )
                    .vertical_scrollbar(&self.scroll)
                    .horizontal_scrollbar(&self.scroll)
                    .into_any_element()
            }
        }
    }

    fn footer(&self, palette: &Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = *palette;
        let ready = self.is_ready() && self.document_count() > 0;
        let count = self.page_count();
        let current = self.current;
        let zoom_label = match self.zoom {
            Zoom::Fit => "Fit page".to_owned(),
            Zoom::FitWidth => "Fit width".to_owned(),
            Zoom::Percent(percent) => format!("{percent}%"),
        };
        let page_focused = self.page_input.focus_handle(cx).is_focused(window);
        let zoom_bounds = self.zoom_bounds.clone();
        let menu_open = self.menu.is_some();
        let hover = palette.hover;
        let laying_out = matches!(self.state, State::Loading) && self.show_skeleton;
        let page_input = self.page_input.clone();
        let pages = h_flex()
            .items_center()
            .gap(px(2.))
            .child(
                icon_button("preview-previous", IconName::ChevronLeft, "Previous page")
                    .keys("PageUp")
                    .dense()
                    .disabled(!ready || current <= 1)
                    .on_click(cx.listener(|this, _, _, cx| this.step_page(-1, cx))),
            )
            .child(
                div()
                    .id("preview-page-input")
                    .w(px(44.))
                    .h(px(26.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(px(6.))
                    .rounded(px(RADIUS))
                    .border_1()
                    .border_color(crate::ui::input::control_border(
                        &palette,
                        page_focused,
                        false,
                    ))
                    .bg(palette.control_fill())
                    .shadow(crate::ui::input::control_surface_shadows(
                        &palette,
                        page_focused,
                        false,
                    ))
                    .text_color(palette.ink)
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        page_input.update(cx, |input, cx| input.focus(window, cx));
                    })
                    .child(div().w_full().child(self.page_input.clone())),
            )
            .child(div().px(px(2.)).whitespace_nowrap().child(format!(
                "of {}",
                if count == 0 {
                    "—".to_owned()
                } else {
                    count.to_string()
                }
            )))
            .child(
                icon_button("preview-next", IconName::ChevronRight, "Next page")
                    .keys("PageDown")
                    .dense()
                    .disabled(!ready || current >= count)
                    .on_click(cx.listener(|this, _, _, cx| this.step_page(1, cx))),
            )
            .when(laying_out, |this| {
                this.child(
                    div()
                        .px(px(6.))
                        .text_size(px(12.))
                        .whitespace_nowrap()
                        .child("Laying out pages…"),
                )
            })
            .into_any_element();
        let zoom = h_flex()
            .id("print-zoom-bar")
            .items_center()
            .gap(px(2.))
            .child(
                icon_button("preview-zoom-out", IconName::Minus, "Zoom out")
                    .keys("Mod+-")
                    .dense()
                    .disabled(!ready)
                    .on_click(cx.listener(|this, _, _, cx| this.step_zoom(-1, cx))),
            )
            .child(
                h_flex()
                    .id("preview-zoom")
                    .test_support()
                    .relative()
                    .flex_none()
                    .h(px(28.))
                    .pl(px(8.))
                    .pr(px(6.))
                    .gap(px(4.))
                    .items_center()
                    .rounded(px(RADIUS))
                    .cursor_pointer()
                    .text_color(palette.ink)
                    .whitespace_nowrap()
                    .when(menu_open, |this| this.bg(hover))
                    .when(!ready, |this| this.opacity(0.4))
                    .hover(move |style| style.bg(hover))
                    .active(move |s| s.bg(palette.pressed))
                    .role(gpui_kit::accesskit::Role::ComboBox)
                    .aria_label("Zoom")
                    .when(ready, |this| {
                        this.on_click(
                            cx.listener(|this, _, window, cx| this.open_zoom_menu(window, cx)),
                        )
                    })
                    .child(
                        canvas(move |bounds, _, _| zoom_bounds.set(bounds), |_, _, _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    .child(zoom_label)
                    .child(sized_icon(
                        IconName::ChevronDown,
                        ICON_XS,
                        palette.ink_faint,
                    )),
            )
            .child(
                icon_button("preview-zoom-in", IconName::Plus, "Zoom in")
                    .keys("Mod+=")
                    .dense()
                    .disabled(!ready)
                    .on_click(cx.listener(|this, _, _, cx| this.step_zoom(1, cx))),
            )
            .into_any_element();
        crate::ui::floating_bar()
            .id("print-footer")
            .child(pages)
            .child(crate::ui::toolbar_separator())
            .child(zoom)
            .into_any_element()
    }
}

type PendingPlan = std::pin::Pin<Box<dyn std::future::Future<Output = Result<Plan, String>>>>;

enum PlanFetch {
    Ready(Box<Plan>),
    Pending(PendingPlan),
}

fn fetch_plan(source: PrintSource, catalog: Arc<FieldCatalog>, cx: &App) -> PlanFetch {
    match source {
        PrintSource::Request { request, live, .. } => {
            let fir = request.values.as_ref().map(|values| values.fir.id);
            let Some(fir) = fir else {
                let docs = request
                    .documents
                    .into_iter()
                    .map(|source| DocEntry {
                        id: match source {
                            PreviewDocument::Stored(id) => Some(id),
                            PreviewDocument::Content(_) => None,
                        },
                        title: request.title.clone().into(),
                        source,
                        included: true,
                    })
                    .collect();
                return PlanFetch::Ready(Box::new(Plan {
                    fir: None,
                    title: request.title,
                    note: request.note,
                    export_name: request.export_name,
                    catalog: request.catalog,
                    values: request.values,
                    mode: request.mode,
                    docs,
                }));
            };
            let reply = db(cx).run(move |store| store.fir_documents(fir));
            let included: HashSet<FirDocumentId> = request
                .documents
                .iter()
                .filter_map(|document| match document {
                    PreviewDocument::Stored(id) => Some(*id),
                    PreviewDocument::Content(_) => None,
                })
                .chain(live)
                .collect();
            let content = request
                .documents
                .iter()
                .find_map(|document| match document {
                    PreviewDocument::Content(document) => Some(document.clone()),
                    PreviewDocument::Stored(_) => None,
                });
            PlanFetch::Pending(Box::pin(async move {
                let summaries = reply.await.map_err(|error| error.message())?;
                let mut docs: Vec<DocEntry> = summaries
                    .into_iter()
                    .map(|summary| DocEntry {
                        id: Some(summary.id),
                        title: summary.title.into(),
                        source: match (&content, live) {
                            (Some(document), Some(live)) if live == summary.id => {
                                PreviewDocument::Content(document.clone())
                            }
                            _ => PreviewDocument::Stored(summary.id),
                        },
                        included: included.contains(&summary.id),
                    })
                    .collect();
                if docs.is_empty() {
                    docs = request
                        .documents
                        .into_iter()
                        .map(|source| DocEntry {
                            id: match source {
                                PreviewDocument::Stored(id) => Some(id),
                                PreviewDocument::Content(_) => None,
                            },
                            title: request.title.clone().into(),
                            source,
                            included: true,
                        })
                        .collect();
                }
                Ok(Plan {
                    fir: Some(fir),
                    title: request.title,
                    note: request.note,
                    export_name: request.export_name,
                    catalog: request.catalog,
                    values: request.values,
                    mode: request.mode,
                    docs,
                })
            }))
        }
        PrintSource::Target(PrintTarget::Fir(fir)) => {
            let excluded = excluded_documents(fir, cx);
            let reply = db(cx).run(move |store| store.fir_workspace(fir));
            PlanFetch::Pending(Box::pin(async move {
                let workspace = reply.await.map_err(|error| error.message())?;
                let number = workspace.values.fir.fir.fir_no.clone();
                let docs = workspace
                    .documents
                    .into_iter()
                    .map(|summary| DocEntry {
                        id: Some(summary.id),
                        title: summary.title.into(),
                        source: PreviewDocument::Stored(summary.id),
                        included: !excluded.contains(&summary.id),
                    })
                    .collect();
                let title = format!("FIR {number}");
                Ok(Plan {
                    fir: Some(fir),
                    export_name: title.clone(),
                    title,
                    note: None,
                    catalog,
                    values: Some(Arc::new(workspace.values)),
                    mode: DisplayMode::Values,
                    docs,
                })
            }))
        }
        PrintSource::Target(PrintTarget::Template(template)) => {
            let reply = db(cx).run(move |store| store.template(template));
            PlanFetch::Pending(Box::pin(async move {
                let record = reply.await.map_err(|error| error.message())?;
                Ok(template_plan(record.name, record.document, catalog))
            }))
        }
    }
}

fn template_plan(name: String, document: Document, catalog: Arc<FieldCatalog>) -> Plan {
    Plan {
        fir: None,
        title: name.clone(),
        note: Some("Placeholders show their names".to_owned()),
        export_name: name.clone(),
        catalog,
        values: None,
        mode: DisplayMode::Labels,
        docs: vec![DocEntry {
            id: None,
            title: name.into(),
            source: PreviewDocument::Content(Arc::new(document)),
            included: true,
        }],
    }
}

fn with_pdf_extension(mut path: PathBuf) -> PathBuf {
    if path.extension().is_none() {
        path.set_extension("pdf");
    }
    path
}

fn export_directory() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    match home {
        Some(home) => {
            let documents = home.join("Documents");
            if documents.is_dir() { documents } else { home }
        }
        None => std::env::temp_dir(),
    }
}

impl Focusable for PrintPreview {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PrintPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = *Palette::get(cx);
        let panel = self.panel(&palette, cx);
        let footer = match self.state {
            State::Failed(_) => None,
            _ => Some(self.footer(&palette, window, cx)),
        };
        let area = self.pages_area(&palette, cx);
        let weak = cx.entity().downgrade();
        let probe = canvas(
            |_, _, _| (),
            move |bounds, _, _, cx| {
                weak.update(cx, |this, cx| this.observe(bounds, cx)).ok();
            },
        )
        .absolute()
        .size_full();
        h_flex()
            .id("print-preview")
            .key_context(PRINT_PREVIEW)
            .track_focus(&self.focus)
            .size_full()
            .overflow_hidden()
            .bg(palette.surface)
            .on_action(cx.listener(|this, _: &PreviewNextPage, _, cx| this.step_page(1, cx)))
            .on_action(cx.listener(|this, _: &PreviewPreviousPage, _, cx| this.step_page(-1, cx)))
            .on_action(cx.listener(|this, _: &PreviewZoomIn, _, cx| this.step_zoom(1, cx)))
            .on_action(cx.listener(|this, _: &PreviewZoomOut, _, cx| this.step_zoom(-1, cx)))
            .on_action(cx.listener(|this, _: &PreviewZoomFit, _, cx| this.set_zoom(Zoom::Fit, cx)))
            .on_action(cx.listener(|this, _: &PreviewClose, _, cx| this.close(cx)))
            .on_action(cx.listener(|this, _: &Print, window, cx| this.print(window, cx)))
            .on_action(cx.listener(|this, _: &SavePdf, window, cx| this.export_pdf(window, cx)))
            .on_action(cx.listener(|this, _: &MoveDocumentUp, _, cx| this.move_document(-1, cx)))
            .on_action(cx.listener(|this, _: &MoveDocumentDown, _, cx| this.move_document(1, cx)))
            .child(panel)
            .child(crate::ui::pane_divider())
            .child(
                v_flex().flex_1().min_w_0().h_full().child(
                    div()
                        .id("preview-viewport")
                        .flex_1()
                        .min_h_0()
                        .relative()
                        .overflow_hidden()
                        .bg(palette.sunken)
                        .child(probe)
                        .child(area)
                        .children(footer.map(|footer| {
                            h_flex()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom(px(FLOAT_INSET))
                                .justify_center()
                                .child(footer)
                        })),
                ),
            )
            .children(self.menu.clone().map(|menu| menu.into_any_element()))
    }
}

impl HeaderSource for PrintPreview {
    fn header(&mut self, _: &mut Window, cx: &mut Context<Self>) -> HeaderContent {
        let ready = self.is_ready() && self.document_count() > 0;
        let busy = self.busy;
        let fir = matches!(self.target, Some(PrintTarget::Fir(_)))
            || self.plan.as_ref().is_some_and(|plan| plan.fir.is_some());
        let title = &self.request.title;
        let content = if self.plan.is_none() {
            HeaderContent::new("Print")
        } else if fir {
            HeaderContent::new(format!("Print {title}"))
        } else {
            HeaderContent::element(
                h_flex().items_center().gap(px(8.)).child("Preview").child(
                    div()
                        .mt(px(-2.))
                        .font_weight(FontWeight::NORMAL)
                        .child(ur_inline(title.clone(), UrRole::Body).truncate()),
                ),
            )
        };
        let meta = match &self.request.note {
            Some(note) if self.plan.is_some() => format!("{note} · {}", self.summary()),
            _ if self.plan.is_some() => self.summary(),
            _ => String::new(),
        };
        content
            .meta(meta)
            .action(
                icon_button("preview-export", IconName::FileDown, "Save as PDF")
                    .keys("Mod+Shift+S")
                    .disabled(!ready || busy.is_some())
                    .on_click(cx.listener(|this, _, window, cx| this.export_pdf(window, cx))),
            )
            .action(
                primary_sm(
                    "preview-print",
                    if self.confirm_empty {
                        "Print anyway"
                    } else {
                        "Print"
                    },
                )
                .icon(IconName::Printer)
                .keys("Mod+P")
                .disabled(!ready || busy.is_some())
                .on_click(cx.listener(|this, _, window, cx| this.print(window, cx))),
            )
    }
}
