use chrono::{NaiveDate, NaiveTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Hour,
    Day,
    Week,
    Month,
    Year,
}

impl Unit {
    pub fn from_char(c: char) -> Option<Self> {
        Some(match c {
            'h' => Self::Hour,
            'd' => Self::Day,
            'w' => Self::Week,
            'm' => Self::Month,
            'y' => Self::Year,
            _ => return None,
        })
    }

    pub fn as_char(self) -> char {
        match self {
            Self::Hour => 'h',
            Self::Day => 'd',
            Self::Week => 'w',
            Self::Month => 'm',
            Self::Year => 'y',
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepeatKind {
    /// `+`: shift by the interval once.
    Cumulate,
    /// `++`: shift until in the future, keeping the weekday.
    CatchUp,
    /// `.+`: shift from today.
    Restart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repeater {
    pub kind: RepeatKind,
    pub value: u32,
    pub unit: Unit,
    /// Habit deadline, e.g. the `3d` in `.+2d/3d`.
    pub deadline: Option<(u32, Unit)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Warning {
    /// `--`: applies to the first occurrence only.
    pub first_only: bool,
    pub value: u32,
    pub unit: Unit,
}

/// One date with an optional time or same-day time range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub date: NaiveDate,
    pub time: Option<NaiveTime>,
    pub until: Option<NaiveTime>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum When {
    At(Moment),
    /// `<a>--<b>`
    Range(Moment, Moment),
    /// `<%%(sexp)>`, with any text after the sexp.
    Diary(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timestamp {
    pub active: bool,
    pub when: When,
    pub repeater: Option<Repeater>,
    pub warning: Option<Warning>,
}
