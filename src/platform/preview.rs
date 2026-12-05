//! The clipboard history's right-hand pane: the selected entry's text, with its
//! size and copy time underneath.

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSBox, NSBoxType, NSColor, NSFont, NSTextAlignment, NSTextField, NSView};
use objc2_foundation::{
    NSDate, NSDateFormatter, NSDateFormatterStyle, NSLocale, NSPoint, NSRect, NSSize, NSString,
};

const BODY_FONT_SIZE: f64 = 13.0;
const FOOTER_FONT_SIZE: f64 = 11.5;
const FOOTER_HEIGHT: f64 = 34.0;
const GAP: f64 = 10.0;

/// What the pane shows. `copied_at` is in Unix seconds.
pub struct PreviewModel<'a> {
    pub body: &'a str,
    pub stats: &'a str,
    pub copied_at: Option<u64>,
}

pub struct PreviewPane {
    separator: Retained<NSBox>,
    body: Retained<NSTextField>,
    footer: Retained<NSTextField>,
    date_formatter: Retained<NSDateFormatter>,
}

impl PreviewPane {
    /// Creates the (hidden) views inside `parent`, a flipped view.
    pub fn new(mtm: MainThreadMarker, parent: &NSView) -> Self {
        let separator = NSBox::initWithFrame(NSBox::alloc(mtm), NSRect::ZERO);
        separator.setBoxType(NSBoxType::Separator);

        let body = NSTextField::wrappingLabelWithString(&NSString::new(), mtm);
        body.setFont(Some(&NSFont::systemFontOfSize(BODY_FONT_SIZE)));
        body.setTextColor(Some(&NSColor::labelColor()));
        body.setSelectable(false);
        if let Some(cell) = body.cell() {
            cell.setTruncatesLastVisibleLine(true);
        }

        let footer = NSTextField::wrappingLabelWithString(&NSString::new(), mtm);
        footer.setFont(Some(&NSFont::systemFontOfSize(FOOTER_FONT_SIZE)));
        footer.setTextColor(Some(&NSColor::secondaryLabelColor()));
        footer.setAlignment(NSTextAlignment::Center);
        footer.setSelectable(false);

        for view in [&*separator as &NSView, &body, &footer] {
            view.setHidden(true);
            parent.addSubview(view);
        }
        Self { separator, body, footer, date_formatter: make_date_formatter() }
    }

    /// Lays the pane out in `area` (parent coordinates) and fills it.
    pub fn show(&self, area: NSRect, model: &PreviewModel) {
        let NSRect { origin: NSPoint { x, y }, size: NSSize { width, height } } = area;
        self.separator.setFrame(rect(x, y, 1.0, height));
        let text_x = x + GAP * 2.0;
        let text_width = width - GAP * 2.0;
        self.body.setFrame(rect(text_x, y + GAP, text_width, height - FOOTER_HEIGHT - GAP * 3.0));
        self.footer.setFrame(rect(text_x, y + height - FOOTER_HEIGHT - GAP, text_width, FOOTER_HEIGHT));

        self.body.setStringValue(&NSString::from_str(model.body));
        self.footer.setStringValue(&NSString::from_str(&self.footer_text(model)));
        self.set_hidden(false);
    }

    pub fn hide(&self) {
        self.set_hidden(true);
    }

    fn set_hidden(&self, hidden: bool) {
        for view in [&*self.separator as &NSView, &self.body, &self.footer] {
            view.setHidden(hidden);
        }
    }

    fn footer_text(&self, model: &PreviewModel) -> String {
        match model.copied_at {
            Some(secs) => {
                let date = NSDate::dateWithTimeIntervalSince1970(secs as f64);
                format!("{}\n{} にコピー", model.stats, self.date_formatter.stringFromDate(&date))
            }
            None => model.stats.to_string(),
        }
    }
}

/// "今日 14:10", "昨日 9:05", "2026/12/03 14:10".
fn make_date_formatter() -> Retained<NSDateFormatter> {
    let formatter = NSDateFormatter::new();
    formatter.setLocale(Some(&NSLocale::localeWithLocaleIdentifier(&NSString::from_str("ja_JP"))));
    formatter.setDateStyle(NSDateFormatterStyle::ShortStyle);
    formatter.setTimeStyle(NSDateFormatterStyle::ShortStyle);
    formatter.setDoesRelativeDateFormatting(true);
    formatter
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}
