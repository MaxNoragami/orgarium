//! Calendar state: the shown month, the picked date or range, the view
//! (days, months or years) and a keyboard cursor.
//!
//! Derived from GPUI Kit's `gpui-base` calendar (Apache-2.0); see NOTICE.
use chrono::{Datelike, Days, Local, Months, NaiveDate, Weekday};
use gpui::{Context, EventEmitter, FocusHandle};

/// A controlled calendar value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Date {
    Single(Option<NaiveDate>),
    Range(Option<NaiveDate>, Option<NaiveDate>),
}

impl From<NaiveDate> for Date {
    fn from(value: NaiveDate) -> Self {
        Self::Single(Some(value))
    }
}

impl Date {
    pub fn is_complete(&self) -> bool {
        matches!(self, Self::Single(Some(_)) | Self::Range(Some(_), Some(_)))
    }
    pub fn start(&self) -> Option<NaiveDate> {
        match self {
            Self::Single(d) | Self::Range(d, _) => *d,
        }
    }
    pub fn end(&self) -> Option<NaiveDate> {
        match self {
            Self::Range(_, e) => *e,
            Self::Single(_) => None,
        }
    }
    /// Is `value` one of the picked ends?
    pub fn is_active(&self, value: &NaiveDate) -> bool {
        self.start() == Some(*value) || self.end() == Some(*value)
    }
    /// Is `value` strictly between the two ends of a range?
    pub fn is_in_range(&self, value: &NaiveDate) -> bool {
        matches!(self, Self::Range(Some(a), Some(b)) if a < value && value < b)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarView {
    Day,
    Month,
    Year,
}

/// One event per activation: a click picks, Enter picks and is done.
pub enum CalendarEvent {
    /// A complete date or range was picked by a click.
    Selected(Date),
    /// A complete date or range was picked by Enter: the person is done.
    Confirmed(Date),
}

/// Keys the calendar understands, independent of the key bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Pick,
}

pub struct CalendarState {
    pub focus_handle: FocusHandle,
    view: CalendarView,
    date: Date,
    year: i32,
    month: u32,
    /// The first year of the twenty shown in the year view.
    year_page: i32,
    today: NaiveDate,
    first_day: Weekday,
    /// The day, month or year the keyboard is on.
    cursor: NaiveDate,
    /// Days shown as one span, e.g. both ends of an event, whatever is
    /// being picked.
    span: Option<(NaiveDate, NaiveDate)>,
    /// Days that can be picked, inclusive; outside them days are shown but
    /// disabled (an end can't come before its start).
    limits: (Option<NaiveDate>, Option<NaiveDate>),
    /// One day outside the limits that can still be picked.
    also: Option<NaiveDate>,
    /// The day under the mouse.
    hover: Option<NaiveDate>,
    /// Picking the end of a range that starts on this day.
    anchor: Option<NaiveDate>,
}

impl EventEmitter<CalendarEvent> for CalendarState {}

impl CalendarState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let today = Local::now().date_naive();
        Self {
            focus_handle: cx.focus_handle(),
            view: CalendarView::Day,
            date: Date::Single(None),
            year: today.year(),
            month: today.month(),
            year_page: today.year() - today.year().rem_euclid(20),
            today,
            first_day: Weekday::Mon,
            cursor: today,
            span: None,
            limits: (None, None),
            also: None,
            hover: None,
            anchor: None,
        }
    }

    /// Use `today` instead of the clock (for tests and playbooks).
    pub fn with_today(mut self, today: NaiveDate) -> Self {
        self.today = today;
        if self.date.start().is_none() {
            self.show(today);
        }
        self
    }

    pub fn first_day_of_week(mut self, day: Weekday) -> Self {
        self.first_day = day;
        self
    }

    /// Pick `date` and show its month, without emitting.
    pub fn set_date(&mut self, date: impl Into<Date>) {
        self.date = date.into();
        if let Some(d) = self.date.start() {
            self.show(d);
        }
    }

    /// Show the month of `d` and put the cursor on it.
    pub fn show(&mut self, d: NaiveDate) {
        self.cursor = d;
        self.year = d.year();
        self.month = d.month();
        self.year_page = d.year() - d.year().rem_euclid(20);
    }

    /// Show the days from `a` to `b` as one span.
    pub fn set_span(&mut self, span: Option<(NaiveDate, NaiveDate)>) {
        self.span = span;
    }
    pub fn span(&self) -> Option<(NaiveDate, NaiveDate)> {
        self.span
    }
    /// Only days from `min` to `max` can be picked.
    pub fn set_limits(&mut self, min: Option<NaiveDate>, max: Option<NaiveDate>) {
        self.limits = (min, max);
    }
    /// `day` can be picked even outside the limits.
    pub fn also_allow(&mut self, day: Option<NaiveDate>) {
        self.also = day;
    }
    pub fn allows(&self, d: NaiveDate) -> bool {
        self.also == Some(d)
            || self.limits.0.is_none_or(|m| d >= m) && self.limits.1.is_none_or(|m| d <= m)
    }
    /// Pick the end of a range starting on `start`: the band follows the
    /// mouse, or the cursor, until a day is picked.
    pub fn set_anchor(&mut self, start: Option<NaiveDate>) {
        self.anchor = start;
    }
    /// The start of the range whose end is being picked.
    pub fn anchor(&self) -> Option<NaiveDate> {
        match self.date {
            Date::Range(Some(a), None) => Some(a),
            _ => self.anchor,
        }
    }
    /// The mouse entered `day` (`on`) or left it; true if that changed it.
    pub fn hover(&mut self, day: NaiveDate, on: bool) -> bool {
        let next = if on {
            Some(day)
        } else {
            self.hover.filter(|d| *d != day)
        };
        let changed = next != self.hover;
        self.hover = next;
        changed
    }
    pub fn hovered(&self) -> Option<NaiveDate> {
        self.hover
    }
    /// The days drawn as one band: while an end is picked, from its start
    /// to the day under the mouse (or the cursor) if that day can be
    /// picked; otherwise the span, or the picked range.
    pub fn band(&self) -> Option<(NaiveDate, NaiveDate)> {
        let preview = self.anchor().and_then(|a| {
            let to = self.hover.unwrap_or(self.cursor);
            (to >= a && self.allows(to)).then_some((a, to))
        });
        let picked = match self.date {
            Date::Range(Some(a), Some(b)) => Some((a, b)),
            _ => None,
        };
        preview.or(self.span).or(picked)
    }
    pub fn date(&self) -> Date {
        self.date
    }
    pub fn view(&self) -> CalendarView {
        self.view
    }
    pub fn set_view(&mut self, view: CalendarView) {
        self.view = view;
    }
    pub fn today(&self) -> NaiveDate {
        self.today
    }
    pub fn cursor(&self) -> NaiveDate {
        self.cursor
    }
    pub fn first_day(&self) -> Weekday {
        self.first_day
    }
    pub fn year(&self) -> i32 {
        self.year
    }
    pub fn month(&self) -> u32 {
        self.month
    }
    pub fn years_on_page(&self) -> std::ops::Range<i32> {
        self.year_page..self.year_page + 20
    }

    /// Pick `value`; true once the date (or range) is complete.
    pub fn select_date(&mut self, value: NaiveDate) -> bool {
        if !self.allows(value) {
            return false;
        }
        self.date = match self.date {
            Date::Single(_) => Date::Single(Some(value)),
            Date::Range(Some(start), None) if value >= start => {
                Date::Range(Some(start), Some(value))
            }
            Date::Range(..) => Date::Range(Some(value), None),
        };
        self.cursor = value;
        self.date.is_complete()
    }

    /// Pick `value` by a click and emit [`CalendarEvent::Selected`] once complete.
    pub fn activate_date(&mut self, value: NaiveDate, cx: &mut Context<Self>) -> bool {
        self.activate(value, CalendarEvent::Selected, cx)
    }

    /// Pick `value` and emit `event` with the date once it is complete.
    fn activate(
        &mut self,
        value: NaiveDate,
        event: fn(Date) -> CalendarEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let complete = self.select_date(value);
        if value.month() != self.month || value.year() != self.year {
            self.show(value);
        }
        if complete {
            cx.emit(event(self.date));
        }
        cx.notify();
        complete
    }

    /// Step the shown month (in the day view) or year page.
    pub fn page(&mut self, forward: bool) {
        match self.view {
            CalendarView::Day => {
                let d = shift_months(self.first_shown(), if forward { 1 } else { -1 });
                let day = self.cursor.day().min(days_in(d));
                self.show(d.with_day(day).unwrap_or(d));
            }
            CalendarView::Month => self.year += if forward { 1 } else { -1 },
            CalendarView::Year => self.year_page += if forward { 20 } else { -20 },
        }
    }

    pub fn select_month(&mut self, month: u32) {
        self.month = month;
        self.view = CalendarView::Day;
        let first = self.first_shown();
        self.cursor = first
            .with_day(self.cursor.day().min(days_in(first)))
            .unwrap_or(first);
    }

    pub fn select_year(&mut self, year: i32) {
        self.year = year;
        self.view = CalendarView::Month;
    }

    fn first_shown(&self) -> NaiveDate {
        NaiveDate::from_ymd_opt(self.year, self.month, 1).unwrap_or(self.today)
    }

    /// The weeks of the shown month, from the first day of the week.
    pub fn weeks(&self) -> Vec<[NaiveDate; 7]> {
        weeks(self.first_shown(), self.first_day)
    }

    /// Move the keyboard cursor; `Pick` picks what it is on. Returns
    /// whether a date was picked.
    pub fn nav(&mut self, nav: Nav, cx: &mut Context<Self>) -> bool {
        let picked = match self.view {
            CalendarView::Day => self.nav_days(nav, cx),
            CalendarView::Month => {
                let step = |m: u32, by: i32| ((m as i32 - 1 + by).rem_euclid(12) + 1) as u32;
                match nav {
                    Nav::Left => self.month = step(self.month, -1),
                    Nav::Right => self.month = step(self.month, 1),
                    Nav::Up => self.month = step(self.month, -3),
                    Nav::Down => self.month = step(self.month, 3),
                    Nav::PageUp | Nav::PageDown => self.page(nav == Nav::PageDown),
                    Nav::Home => self.month = 1,
                    Nav::End => self.month = 12,
                    Nav::Pick => self.select_month(self.month),
                }
                false
            }
            CalendarView::Year => {
                match nav {
                    Nav::Left => self.year -= 1,
                    Nav::Right => self.year += 1,
                    Nav::Up => self.year -= 5,
                    Nav::Down => self.year += 5,
                    Nav::PageUp => self.year -= 20,
                    Nav::PageDown => self.year += 20,
                    Nav::Home => self.year = self.year_page,
                    Nav::End => self.year = self.year_page + 19,
                    Nav::Pick => self.select_year(self.year),
                }
                if !self.years_on_page().contains(&self.year) {
                    self.year_page = self.year - self.year.rem_euclid(20);
                }
                false
            }
        };
        cx.notify();
        picked
    }

    fn nav_days(&mut self, nav: Nav, cx: &mut Context<Self>) -> bool {
        self.hover = None;
        let c = self.cursor;
        let back =
            (7 + c.weekday().num_days_from_monday() - self.first_day.num_days_from_monday()) % 7;
        let to = match nav {
            Nav::Left => c.pred_opt(),
            Nav::Right => c.succ_opt(),
            Nav::Up => c.checked_sub_days(Days::new(7)),
            Nav::Down => c.checked_add_days(Days::new(7)),
            Nav::PageUp => c.checked_sub_months(Months::new(1)),
            Nav::PageDown => c.checked_add_months(Months::new(1)),
            Nav::Home => c.checked_sub_days(Days::new(back.into())),
            Nav::End => c.checked_add_days(Days::new((6 - back).into())),
            Nav::Pick => return self.activate(c, CalendarEvent::Confirmed, cx),
        };
        if let Some(d) = to {
            self.show(d);
        }
        false
    }
}

fn shift_months(first: NaiveDate, by: i32) -> NaiveDate {
    let m = Months::new(by.unsigned_abs());
    if by >= 0 {
        first.checked_add_months(m)
    } else {
        first.checked_sub_months(m)
    }
    .unwrap_or(first)
}

fn days_in(first: NaiveDate) -> u32 {
    let next = shift_months(first, 1);
    (next - first).num_days() as u32
}

/// The weeks covering the month that starts at `first`, each starting on
/// `first_day`. Five or six weeks, as the month needs.
pub fn weeks(first: NaiveDate, first_day: Weekday) -> Vec<[NaiveDate; 7]> {
    let back = (7 + first.weekday().num_days_from_monday() - first_day.num_days_from_monday()) % 7;
    let start = first - Days::new(back.into());
    let end = shift_months(first, 1);
    let count = ((end - start).num_days() as usize).div_ceil(7);
    (0..count)
        .map(|w| std::array::from_fn(|d| start + Days::new((w * 7 + d) as u64)))
        .collect()
}
