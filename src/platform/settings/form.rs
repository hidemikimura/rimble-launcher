//! Building blocks for the settings tabs: a label column on the left and
//! controls on the right, laid out top-down in a flipped view.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSButton, NSColor, NSFont, NSPopUpButton, NSTextAlignment, NSTextField, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use super::super::views::FlippedView;
use crate::settings_choices::Choice;

pub const TAB_WIDTH: f64 = 640.0;
pub const TAB_HEIGHT: f64 = 400.0;
pub const LABEL_WIDTH: f64 = 210.0;
pub const CONTROL_X: f64 = LABEL_WIDTH + 36.0;
pub const CONTROL_WIDTH: f64 = TAB_WIDTH - CONTROL_X - 36.0;
pub const ROW_HEIGHT: f64 = 26.0;
const LABEL_X: f64 = 20.0;
const NOTE_FONT_SIZE: f64 = 11.0;
const NOTE_LINE_HEIGHT: f64 = 16.0;

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

/// A tab page plus a cursor that hands out vertical positions.
pub struct Form {
    pub view: Retained<FlippedView>,
    mtm: MainThreadMarker,
    y: f64,
}

impl Form {
    pub fn new(mtm: MainThreadMarker) -> Self {
        Self { view: FlippedView::new(mtm, rect(0.0, 0.0, TAB_WIDTH, TAB_HEIGHT)), mtm, y: 30.0 }
    }

    /// Adds a right-aligned row label and returns the row's top y.
    pub fn row(&mut self, label: &str) -> f64 {
        let y = self.y;
        let field = NSTextField::labelWithString(&NSString::from_str(label), self.mtm);
        field.setAlignment(NSTextAlignment::Right);
        field.setFrame(rect(LABEL_X, y + 4.0, LABEL_WIDTH, 18.0));
        self.view.addSubview(&field);
        self.y += ROW_HEIGHT + 14.0;
        y
    }

    /// Adds `view` at the control column of the row starting at `y`.
    pub fn place(&self, view: &NSView, y: f64, width: f64, height: f64) {
        view.setFrame(rect(CONTROL_X, y, width, height));
        self.view.addSubview(view);
    }

    /// Top y of the next element.
    pub fn cursor(&self) -> f64 {
        self.y
    }

    /// Reserves extra vertical space (e.g. for a table under a row).
    pub fn advance(&mut self, height: f64) {
        self.y += height;
    }

    /// Adds wrapping secondary text under the previous row.
    pub fn note(&mut self, text: &str) {
        let lines = text.lines().count().max(1) as f64;
        let height = lines * NOTE_LINE_HEIGHT;
        let field = NSTextField::wrappingLabelWithString(&NSString::from_str(text), self.mtm);
        field.setFont(Some(&NSFont::systemFontOfSize(NOTE_FONT_SIZE)));
        field.setTextColor(Some(&NSColor::secondaryLabelColor()));
        field.setFrame(rect(CONTROL_X, self.y - 10.0, CONTROL_WIDTH, height));
        self.view.addSubview(&field);
        self.y += height + 8.0;
    }
}

pub fn button(mtm: MainThreadMarker, title: &str, target: &AnyObject, action: Sel) -> Retained<NSButton> {
    // SAFETY: `target` implements `action` and outlives the button.
    unsafe {
        NSButton::buttonWithTitle_target_action(&NSString::from_str(title), Some(target), Some(action), mtm)
    }
}

pub fn checkbox(mtm: MainThreadMarker, title: &str, target: &AnyObject, action: Sel) -> Retained<NSButton> {
    // SAFETY: `target` implements `action` and outlives the checkbox.
    unsafe {
        NSButton::checkboxWithTitle_target_action(&NSString::from_str(title), Some(target), Some(action), mtm)
    }
}

/// A pop-up menu listing `choices` with `selected` chosen.
pub fn popup<T>(
    mtm: MainThreadMarker,
    choices: &[Choice<T>],
    selected: Option<usize>,
    target: &AnyObject,
    action: Sel,
) -> Retained<NSPopUpButton> {
    let popup = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
    choices.iter().for_each(|c| popup.addItemWithTitle(&NSString::from_str(&c.label)));
    if let Some(index) = selected {
        popup.selectItemAtIndex(index as isize);
    }
    // SAFETY: `target` implements `action` and outlives the pop-up.
    unsafe {
        popup.setTarget(Some(target));
        popup.setAction(Some(action));
    }
    popup
}
