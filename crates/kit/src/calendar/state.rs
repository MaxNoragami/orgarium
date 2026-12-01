//! Calendar state: the shown month, the view (days, months or years), the
//! keyboard cursor and the day under the pointer. The owner keeps it and
//! applies the calendar's events to it; which days are picked, and which
//! can be, is the owner's.
//!
//! Derived from GPUI Kit's `gpui-base` calendar (Apache-2.0); see NOTICE.
use chrono::{Datelike, Days, Months, NaiveDate, Weekday};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarView {
    Day,
    Month,
    Year,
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

/// What the calendar tells its owner: one event per press, move, release
/// or key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarEvent {
    /// The pointer moved onto a day with no button down, or off the days.
    Hover(Option<NaiveDate>),
    /// The button went down on a day.
    Press(NaiveDate),
    /// The pointer moved onto a day with the button down, once it has gone
    /// a few pixels from the press.
    Drag(NaiveDate),
    /// The button came up on a day, or off the days. With no drag since
    /// the press, the owner takes it as a click on the pressed day.
    Release(Option<NaiveDate>),
    /// The press ended with no release on the calendar: the button was up
    /// when the pointer moved, or the window lost the pointer or the keys.
    Cancel,
    /// A day activated without the pointer, as by a screen reader.
    Activate(NaiveDate),
    /// A key, with Shift held or not.
    Key(Nav, bool),
    /// The previous or next month (or year page).
    Page(bool),
    /// The month or year toggle in the header.
    View(CalendarView),
    /// A month picked in the month view.
    Month(u32),
    /// A year picked in the year view.
    Year(i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarState {
    view: CalendarView,
    year: i32,
    month: u32,
    /// The first year of the twenty shown in the year view.
    year_page: i32,
    today: NaiveDate,
    first_day: Weekday,
    /// The day, month or year the keyboard is on.
    cursor: NaiveDate,
    /// The day under the pointer.
    hover: Option<NaiveDate>,
}

impl CalendarState {
    /// The month of `today`, with the cursor on it.
    pub fn new(today: NaiveDate) -> Self {
        let mut s = Self {
            view: CalendarView::Day,
            year: today.year(),
            month: today.month(),
            year_page: 0,
            today,
            first_day: Weekday::Mon,
            cursor: today,
            hover: None,
        };
        s.show(today);
        s
    }

    pub fn first_day_of_week(mut self, day: Weekday) -> Self {
        self.first_day = day;
        self
    }

    /// Show the month of `d` and put the cursor on it.
    pub fn show(&mut self, d: NaiveDate) {
        self.cursor = d;
        self.year = d.year();
        self.month = d.month();
        self.year_page = d.year() - d.year().rem_euclid(20);
    }

    pub fn hovered(&self) -> Option<NaiveDate> {
        self.hover
    }
    pub fn view(&self) -> CalendarView {
        self.view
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

    /// Move through months and years and keep the hover and the cursor as
    /// `e` says. Picking a day is the owner's: this returns the day a
    /// Pick key is on, in the day view.
    pub fn apply(&mut self, e: &CalendarEvent) -> Option<NaiveDate> {
        match *e {
            CalendarEvent::Hover(d) => self.hover = d,
            CalendarEvent::Press(d) | CalendarEvent::Drag(d) => self.hover = Some(d),
            CalendarEvent::Release(_) | CalendarEvent::Activate(_) | CalendarEvent::Cancel => {}
            CalendarEvent::Key(nav, _) => return self.nav(nav),
            CalendarEvent::Page(forward) => self.page(forward),
            CalendarEvent::View(to) => {
                self.view = if self.view == to {
                    CalendarView::Day
                } else {
                    to
                };
            }
            CalendarEvent::Month(m) => self.select_month(m),
            CalendarEvent::Year(y) => self.select_year(y),
        }
        None
    }

    /// Step the shown month (in the day view) or year page.
    fn page(&mut self, forward: bool) {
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

    fn select_month(&mut self, month: u32) {
        self.month = month.clamp(1, 12);
        self.view = CalendarView::Day;
        let first = self.first_shown();
        self.cursor = first
            .with_day(self.cursor.day().min(days_in(first)))
            .unwrap_or(first);
    }

    fn select_year(&mut self, year: i32) {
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

    /// Where `nav` takes the day `d` in the day view; none for Pick.
    pub fn step(&self, d: NaiveDate, nav: Nav) -> Option<NaiveDate> {
        let back =
            (7 + d.weekday().num_days_from_monday() - self.first_day.num_days_from_monday()) % 7;
        match nav {
            Nav::Left => d.pred_opt(),
            Nav::Right => d.succ_opt(),
            Nav::Up => d.checked_sub_days(Days::new(7)),
            Nav::Down => d.checked_add_days(Days::new(7)),
            Nav::PageUp => d.checked_sub_months(Months::new(1)),
            Nav::PageDown => d.checked_add_months(Months::new(1)),
            Nav::Home => d.checked_sub_days(Days::new(back.into())),
            Nav::End => d.checked_add_days(Days::new((6 - back).into())),
            Nav::Pick => None,
        }
    }

    /// Move the keyboard cursor; returns the day Pick is on.
    fn nav(&mut self, nav: Nav) -> Option<NaiveDate> {
        match self.view {
            CalendarView::Day => {
                self.hover = None;
                if nav == Nav::Pick {
                    return Some(self.cursor);
                }
                if let Some(d) = self.step(self.cursor, nav) {
                    self.show(d);
                }
            }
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
            }
        }
        None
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
