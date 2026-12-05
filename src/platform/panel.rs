//! The launcher window: a search field above a list of result rows.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBox, NSBoxType, NSColor, NSEvent, NSFocusRingType, NSFont,
    NSFontWeightMedium, NSGlassEffectView, NSImage, NSImageScaling, NSImageView, NSLineBreakMode, NSScreen,
    NSStatusWindowLevel, NSTextField, NSTitlePosition, NSView, NSWindowCollectionBehavior,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use super::delegate::EventDelegate;
use super::preview::{PreviewModel, PreviewPane};
use super::views::{FlippedView, LauncherPanel};

const PANEL_WIDTH: f64 = 700.0;
/// Clipboard history is wider: the list on the left, the preview on the right.
const PREVIEW_PANEL_WIDTH: f64 = 900.0;
const PREVIEW_LIST_WIDTH: f64 = 440.0;
const FIELD_AREA_HEIGHT: f64 = 64.0;
const FIELD_HEIGHT: f64 = 32.0;
const FIELD_FONT_SIZE: f64 = 24.0;
const SEARCH_ICON_SIZE: f64 = 22.0;
const ROW_HEIGHT: f64 = 50.0;
const ROW_ICON_SIZE: f64 = 32.0;
const TITLE_FONT_SIZE: f64 = 15.0;
const SUBTITLE_FONT_SIZE: f64 = 11.5;
const LIST_PADDING: f64 = 8.0;
const HORIZONTAL_INSET: f64 = 18.0;
const CORNER_RADIUS: f64 = 22.0;
/// Transparent border around the glass so its shadow is not clipped by the window
/// (a clipped shadow shows up as grey corners over light backgrounds).
const SHADOW_MARGIN: f64 = 32.0;
const ROW_CORNER_RADIUS: f64 = 12.0;
const SELECTION_ALPHA: f64 = 0.28;
/// Top edge of the panel as a fraction of the screen's visible height.
const TOP_POSITION_RATIO: f64 = 0.78;

/// What one visible row should show.
pub struct RowModel<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub icon: &'a NSImage,
    pub selected: bool,
}

struct RowViews {
    container: Retained<FlippedView>,
    highlight: Retained<NSBox>,
    icon: Retained<NSImageView>,
    title: Retained<NSTextField>,
    subtitle: Retained<NSTextField>,
}

pub struct PanelUi {
    panel: Retained<LauncherPanel>,
    field: Retained<NSTextField>,
    content: Retained<FlippedView>,
    rows: RefCell<Vec<RowViews>>,
    preview: PreviewPane,
    /// Screen y of the panel's top edge, kept fixed while the height changes.
    top_y: Cell<f64>,
    /// Screen x of the panel's centre, kept fixed while the width changes.
    center_x: Cell<f64>,
    /// Current glass width.
    width: Cell<f64>,
}

impl PanelUi {
    pub fn new(mtm: MainThreadMarker, delegate: &EventDelegate, visible_rows: usize) -> Self {
        let panel = make_panel(mtm);
        let content = FlippedView::new(mtm, rect(0.0, 0.0, PANEL_WIDTH, FIELD_AREA_HEIGHT));
        content.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        let glass = NSGlassEffectView::new(mtm);
        glass.setCornerRadius(CORNER_RADIUS);
        glass.setContentView(Some(&content));
        panel.setContentView(Some(&make_shadow_container(mtm, &glass)));

        content.addSubview(&make_search_icon(mtm));
        let field = make_field(mtm);
        content.addSubview(&field);
        let rows: Vec<RowViews> = (0..visible_rows).map(|i| make_row(mtm, i)).collect();
        rows.iter().for_each(|row| content.addSubview(&row.container));
        let preview = PreviewPane::new(mtm, &content);

        // SAFETY: the delegate is owned by the Controller, which outlives the field.
        unsafe { field.setDelegate(Some(ProtocolObject::from_ref(delegate))) };
        panel.setDelegate(Some(ProtocolObject::from_ref(delegate)));
        Self {
            panel,
            field,
            content,
            rows: RefCell::new(rows),
            preview,
            top_y: Cell::new(0.0),
            center_x: Cell::new(0.0),
            width: Cell::new(PANEL_WIDTH),
        }
    }

    pub fn visible_rows(&self) -> usize {
        self.rows.borrow().len()
    }

    /// Rebuilds the row views for a new row count.
    pub fn set_visible_rows(&self, mtm: MainThreadMarker, count: usize) {
        if count == self.visible_rows() {
            return;
        }
        let new_rows: Vec<RowViews> = (0..count).map(|i| make_row(mtm, i)).collect();
        new_rows.iter().for_each(|row| self.content.addSubview(&row.container));
        let old_rows = self.rows.replace(new_rows);
        old_rows.iter().for_each(|row| row.container.removeFromSuperview());
    }

    pub fn query(&self) -> String {
        self.field.stringValue().to_string()
    }

    pub fn reset_query(&self, placeholder: &str) {
        self.field.setStringValue(&NSString::new());
        self.field.setPlaceholderString(Some(&NSString::from_str(placeholder)));
    }

    pub fn is_visible(&self) -> bool {
        self.panel.isVisible()
    }

    /// Updates the rows (and the preview pane, when given) and resizes the panel to fit.
    pub fn render(&self, models: &[RowModel], preview: Option<&PreviewModel>) {
        let rows = self.rows.borrow();
        let (width, list_width) = match preview {
            Some(_) => (PREVIEW_PANEL_WIDTH, PREVIEW_LIST_WIDTH),
            None => (PANEL_WIDTH, PANEL_WIDTH),
        };
        let slots = models.iter().map(Some).chain(std::iter::repeat(None));
        for (index, (row, model)) in rows.iter().zip(slots).enumerate() {
            row.container.setFrame(row_frame(index, list_width));
            match model {
                Some(model) => fill_row(row, model),
                None => row.container.setHidden(true),
            }
        }
        // The preview pane keeps the full height so its size does not jump while typing.
        let shown = if preview.is_some() { rows.len() } else { models.len().min(rows.len()) };
        let list_height = if shown == 0 { 0.0 } else { shown as f64 * ROW_HEIGHT + LIST_PADDING * 2.0 };
        match preview {
            Some(model) => {
                let area_width = width - list_width - HORIZONTAL_INSET;
                self.preview.show(rect(list_width, FIELD_AREA_HEIGHT, area_width, list_height), model);
            }
            None => self.preview.hide(),
        }
        self.width.set(width);
        let height = FIELD_AREA_HEIGHT + list_height;
        self.panel.setFrame_display(self.frame_for(height), true);
    }

    /// Window frame for the current width and `glass_height`, keeping centre and top fixed.
    fn frame_for(&self, glass_height: f64) -> NSRect {
        let width = self.width.get();
        window_frame(self.center_x.get() - width / 2.0, self.top_y.get(), width, glass_height)
    }

    /// Positions the panel on the screen under the mouse and focuses the field.
    pub fn show(&self, mtm: MainThreadMarker) {
        if let Some(visible) = screen_under_mouse(mtm).map(|s| s.visibleFrame()) {
            self.center_x.set(visible.origin.x + visible.size.width / 2.0);
            self.top_y.set(visible.origin.y + visible.size.height * TOP_POSITION_RATIO);
        }
        let height = self.panel.frame().size.height - SHADOW_MARGIN * 2.0;
        self.panel.setFrame_display(self.frame_for(height), true);
        self.panel.makeKeyAndOrderFront(None);
        self.panel.makeFirstResponder(Some(&self.field));
    }

    pub fn hide(&self) {
        self.panel.orderOut(None);
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

/// The window frame for a glass panel whose top-left corner is at (`left`, `top`).
fn window_frame(left: f64, top: f64, glass_width: f64, glass_height: f64) -> NSRect {
    rect(
        left - SHADOW_MARGIN,
        top - glass_height - SHADOW_MARGIN,
        glass_width + SHADOW_MARGIN * 2.0,
        glass_height + SHADOW_MARGIN * 2.0,
    )
}

/// Frame of row `index` in a list column `list_width` wide.
fn row_frame(index: usize, list_width: f64) -> NSRect {
    let y = FIELD_AREA_HEIGHT + LIST_PADDING + index as f64 * ROW_HEIGHT;
    rect(LIST_PADDING, y, list_width - LIST_PADDING * 2.0, ROW_HEIGHT)
}

/// A clear view that holds the glass inset by `SHADOW_MARGIN` on every side.
fn make_shadow_container(mtm: MainThreadMarker, glass: &NSGlassEffectView) -> Retained<NSView> {
    let frame = window_frame(0.0, FIELD_AREA_HEIGHT, PANEL_WIDTH, FIELD_AREA_HEIGHT);
    let container =
        NSView::initWithFrame(NSView::alloc(mtm), rect(0.0, 0.0, frame.size.width, frame.size.height));
    glass.setFrame(rect(SHADOW_MARGIN, SHADOW_MARGIN, PANEL_WIDTH, FIELD_AREA_HEIGHT));
    glass.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    container.addSubview(glass);
    container
}

fn make_panel(mtm: MainThreadMarker) -> Retained<LauncherPanel> {
    let panel = LauncherPanel::new(mtm, window_frame(0.0, FIELD_AREA_HEIGHT, PANEL_WIDTH, FIELD_AREA_HEIGHT));
    panel.setLevel(NSStatusWindowLevel);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Transient,
    );
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    // The glass view draws its own shadow; a window shadow would be rectangular.
    panel.setHasShadow(false);
    panel.setHidesOnDeactivate(false);
    panel.setMovable(false);
    // SAFETY: the panel is owned by PanelUi for the app's lifetime.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel
}

fn make_search_icon(mtm: MainThreadMarker) -> Retained<NSImageView> {
    let y = (FIELD_AREA_HEIGHT - SEARCH_ICON_SIZE) / 2.0;
    let view = NSImageView::initWithFrame(
        NSImageView::alloc(mtm),
        rect(HORIZONTAL_INSET, y, SEARCH_ICON_SIZE, SEARCH_ICON_SIZE),
    );
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str("magnifyingglass"),
        None,
    );
    view.setImage(image.as_deref());
    view.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    view.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    view
}

fn make_field(mtm: MainThreadMarker) -> Retained<NSTextField> {
    let x = HORIZONTAL_INSET + SEARCH_ICON_SIZE + 12.0;
    let font = NSFont::systemFontOfSize(FIELD_FONT_SIZE);
    let y = field_top(FIELD_AREA_HEIGHT, font.ascender(), font.capHeight());
    let field = NSTextField::initWithFrame(
        NSTextField::alloc(mtm),
        rect(x, y, PANEL_WIDTH - x - HORIZONTAL_INSET, FIELD_HEIGHT),
    );
    field.setBezeled(false);
    field.setBordered(false);
    field.setDrawsBackground(false);
    field.setFocusRingType(NSFocusRingType::None);
    field.setFont(Some(&font));
    field.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
    if let Some(cell) = field.cell() {
        cell.setUsesSingleLineMode(true);
        cell.setScrollable(true);
    }
    field
}

/// The field's top edge that puts the middle of the capital letters (and so of
/// the search icon) at the middle of an area `area_height` tall. The field draws
/// its line from its top edge, so a centred frame would sit the text too high.
fn field_top(area_height: f64, ascender: f64, cap_height: f64) -> f64 {
    area_height / 2.0 - (ascender - cap_height / 2.0)
}

fn make_label(mtm: MainThreadMarker, font: &NSFont, color: &NSColor) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::new(), mtm);
    label.setFont(Some(font));
    label.setTextColor(Some(color));
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label
}

fn make_row(mtm: MainThreadMarker, index: usize) -> RowViews {
    let frame = row_frame(index, PANEL_WIDTH);
    let width = frame.size.width;
    let container = FlippedView::new(mtm, frame);

    let highlight = NSBox::initWithFrame(NSBox::alloc(mtm), rect(0.0, 0.0, width, ROW_HEIGHT));
    highlight.setBoxType(NSBoxType::Custom);
    highlight.setTitlePosition(NSTitlePosition::NoTitle);
    highlight.setBorderWidth(0.0);
    highlight.setCornerRadius(ROW_CORNER_RADIUS);
    highlight.setFillColor(&NSColor::controlAccentColor().colorWithAlphaComponent(SELECTION_ALPHA));

    let icon_x = HORIZONTAL_INSET - LIST_PADDING;
    let icon = NSImageView::initWithFrame(
        NSImageView::alloc(mtm),
        rect(icon_x, (ROW_HEIGHT - ROW_ICON_SIZE) / 2.0, ROW_ICON_SIZE, ROW_ICON_SIZE),
    );
    icon.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);

    let text_x = icon_x + ROW_ICON_SIZE + 12.0;
    let text_width = width - text_x - HORIZONTAL_INSET;
    let title = make_label(
        mtm,
        &NSFont::systemFontOfSize_weight(TITLE_FONT_SIZE, unsafe { NSFontWeightMedium }),
        &NSColor::labelColor(),
    );
    title.setFrame(rect(text_x, 7.0, text_width, 20.0));
    let subtitle =
        make_label(mtm, &NSFont::systemFontOfSize(SUBTITLE_FONT_SIZE), &NSColor::secondaryLabelColor());
    subtitle.setFrame(rect(text_x, 27.0, text_width, 16.0));

    // Rows change width with the panel (the clipboard list is narrower).
    for view in [&*highlight as &NSView, &title, &subtitle] {
        view.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
    }
    for view in [&*highlight as &NSView, &icon, &title, &subtitle] {
        container.addSubview(view);
    }
    container.setHidden(true);
    RowViews { container, highlight, icon, title, subtitle }
}

fn fill_row(row: &RowViews, model: &RowModel) {
    row.title.setStringValue(&NSString::from_str(model.title));
    row.subtitle.setStringValue(&NSString::from_str(model.subtitle));
    row.icon.setImage(Some(model.icon));
    row.highlight.setHidden(!model.selected);
    row.container.setHidden(false);
}

fn screen_under_mouse(mtm: MainThreadMarker) -> Option<Retained<NSScreen>> {
    let mouse = NSEvent::mouseLocation();
    let contains = |frame: NSRect| {
        mouse.x >= frame.origin.x
            && mouse.x < frame.origin.x + frame.size.width
            && mouse.y >= frame.origin.y
            && mouse.y < frame.origin.y + frame.size.height
    };
    NSScreen::screens(mtm)
        .iter()
        .find(|screen| contains(screen.frame()))
        .or_else(|| NSScreen::mainScreen(mtm))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_text_is_centred_by_its_capital_letters() {
        // Capitals span from ascender - cap_height to ascender below the field's top.
        let top = field_top(64.0, 23.0, 17.0);
        let cap_middle = top + 23.0 - 17.0 / 2.0;
        assert_eq!(cap_middle, 32.0);
    }
}
