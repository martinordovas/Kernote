//! Compact date/time picker button backed by a popover calendar and spin buttons.

use std::cell::RefCell;
use std::rc::Rc;

use chrono::{DateTime, Local, TimeZone, Utc};
use gtk::prelude::*;

use super::util::format_compact_datetime;

type Callback = Rc<dyn Fn(Option<DateTime<Utc>>)>;

#[derive(Clone)]
struct PickerState {
    label: gtk::Label,
    calendar: gtk::Calendar,
    hour: gtk::SpinButton,
    minute: gtk::SpinButton,
    value: Rc<RefCell<Option<DateTime<Utc>>>>,
    placeholder: Rc<RefCell<String>>,
    on_change: Rc<RefCell<Option<Callback>>>,
}

#[derive(Clone)]
pub struct DateTimePicker {
    pub widget: gtk::MenuButton,
    state: PickerState,
}

impl DateTimePicker {
    pub fn new(placeholder: &str) -> Self {
        let label = gtk::Label::new(Some(placeholder));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        label.add_css_class("hint-text");
        let icon = gtk::Image::from_icon_name("x-office-calendar-symbolic");
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        content.append(&icon);
        content.append(&label);

        let button = gtk::MenuButton::new();
        button.set_child(Some(&content));
        button.set_hexpand(true);
        button.add_css_class("flat");

        let popover = gtk::Popover::new();
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 10);
        box_.set_margin_top(12);
        box_.set_margin_bottom(12);
        box_.set_margin_start(12);
        box_.set_margin_end(12);

        let calendar = gtk::Calendar::new();
        box_.append(&calendar);

        let time_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        time_row.set_halign(gtk::Align::Center);
        let hour = gtk::SpinButton::with_range(0.0, 23.0, 1.0);
        hour.set_orientation(gtk::Orientation::Vertical);
        hour.set_digits(0);
        hour.set_numeric(true);
        hour.set_wrap(true);
        let colon = gtk::Label::new(Some(":"));
        let minute = gtk::SpinButton::with_range(0.0, 59.0, 1.0);
        minute.set_orientation(gtk::Orientation::Vertical);
        minute.set_digits(0);
        minute.set_numeric(true);
        minute.set_wrap(true);
        time_row.append(&hour);
        time_row.append(&colon);
        time_row.append(&minute);
        box_.append(&time_row);

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        actions.set_halign(gtk::Align::Center);
        let today_button = gtk::Button::with_label("Today");
        today_button.add_css_class("flat");
        let clear_button = gtk::Button::with_label("Clear");
        clear_button.add_css_class("flat");
        let done_button = gtk::Button::with_label("Done");
        done_button.add_css_class("suggested-action");
        actions.append(&today_button);
        actions.append(&clear_button);
        actions.append(&done_button);
        box_.append(&actions);

        popover.set_child(Some(&box_));
        button.set_popover(Some(&popover));

        let now = Local::now();
        calendar.set_year(now.year());
        calendar.set_month(now.month0() as i32);
        calendar.set_day(now.day() as i32);
        hour.set_value(now.hour() as f64);
        minute.set_value(now.minute() as f64);

        let state = PickerState {
            label,
            calendar,
            hour,
            minute,
            value: Rc::new(RefCell::new(None)),
            placeholder: Rc::new(RefCell::new(placeholder.to_owned())),
            on_change: Rc::new(RefCell::new(None)),
        };

        {
            let state = state.clone();
            today_button.connect_clicked(move |_| {
                let now = Local::now();
                state.calendar.set_year(now.year());
                state.calendar.set_month(now.month0() as i32);
                state.calendar.set_day(now.day() as i32);
                state.hour.set_value(now.hour() as f64);
                state.minute.set_value(now.minute() as f64);
            });
        }
        {
            let state = state.clone();
            let button = button.clone();
            clear_button.connect_clicked(move |_| {
                state.set_value(None);
                notify(&state, None);
                button.popdown();
            });
        }
        {
            let state = state.clone();
            let button = button.clone();
            done_button.connect_clicked(move |_| {
                let value = state.value_from_controls();
                state.set_value(value);
                notify(&state, value);
                button.popdown();
            });
        }

        Self {
            widget: button,
            state,
        }
    }

    pub fn connect_changed(&self, callback: impl Fn(Option<DateTime<Utc>>) + 'static) {
        *self.state.on_change.borrow_mut() = Some(Rc::new(callback));
    }

    pub fn value(&self) -> Option<DateTime<Utc>> {
        *self.state.value.borrow()
    }

    pub fn set_value(&self, value: Option<DateTime<Utc>>) {
        self.state.set_value(value);
        let label = format_compact_datetime(value);
        if label.is_empty() {
            self.state.label.set_text(&self.state.placeholder.borrow());
            self.state.label.add_css_class("hint-text");
        } else {
            self.state.label.set_text(&label);
            self.state.label.remove_css_class("hint-text");
        }
    }
}

impl PickerState {
    fn value_from_controls(&self) -> Option<DateTime<Utc>> {
        let year = self.calendar.year();
        let month = (self.calendar.month() + 1) as u32;
        let day = self.calendar.day() as u32;
        let hour = self.hour.value() as u32;
        let minute = self.minute.value() as u32;
        Local
            .with_ymd_and_hms(year, month, day, hour, minute, 0)
            .single()
            .map(|value| value.with_timezone(&Utc))
    }

    fn set_value(&self, value: Option<DateTime<Utc>>) {
        *self.value.borrow_mut() = value;
        if let Some(value) = value {
            let local = value.with_timezone(&Local);
            self.calendar.set_year(local.year());
            self.calendar.set_month(local.month0() as i32);
            self.calendar.set_day(local.day() as i32);
            self.hour.set_value(local.hour() as f64);
            self.minute.set_value(local.minute() as f64);
            self.label.set_text(&format_compact_datetime(Some(value)));
            self.label.remove_css_class("hint-text");
        } else {
            self.label.set_text(&self.placeholder.borrow());
            self.label.add_css_class("hint-text");
        }
    }
}

fn notify(state: &PickerState, value: Option<DateTime<Utc>>) {
    if let Some(callback) = state.on_change.borrow().as_ref() {
        callback(value);
    }
}

use chrono::{Datelike, Timelike};
