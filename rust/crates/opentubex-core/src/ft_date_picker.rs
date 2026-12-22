//! Port of the pure decisions in
//! `src/renderer/components/FtDatePicker/FtDatePicker.vue`.
//!
//! Caller boundary: Vue rendering, focus and popup placement, timers,
//! and `Intl` formatting (weekday and month names, field labels) stay
//! with the caller. A JS `Date` at local midnight becomes a plain
//! [`Date`] (`month` counts from 0, like `Date.getMonth()`), and the
//! caller supplies today, the locale's first weekday, and DOM verdicts
//! such as whether a press landed inside the popup. Date-key parsing
//! and `makeDate` mirror `calendar.js` next to the component, ported
//! separately as `calendar.rs`; the small pieces the picker itself
//! needs are kept here so this module stands alone. There is no JS unit
//! test for this component; the tests below follow the source branches.

/// A local calendar day, numbered like JS `Date`: `month` counts from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: i64,
    pub month: i64,
    pub day: i64,
}

/// The events the component emits.
pub const EMITS: [&str; 1] = ["change"];

/// The `value` prop default: no day chosen.
pub const DEFAULT_VALUE: &str = "";

/// The `emptyLabel` prop default.
pub const DEFAULT_EMPTY_LABEL: &str = "";

/// The `invalid` prop default.
pub const DEFAULT_INVALID: bool = false;

/// The `disabled` prop default.
pub const DEFAULT_DISABLED: bool = false;

/// Date keys have four-digit years.
pub const MIN_YEAR: i64 = 1;
/// Date keys have four-digit years.
pub const MAX_YEAR: i64 = 9999;

/// Weeks in the day grid, so it keeps its height from month to month.
pub const GRID_WEEKS: usize = 6;

/// `PHONE_LAYOUT_QUERY` from the phone-layout composable.
pub const PHONE_LAYOUT_QUERY: &str = "(max-width: 600px), (max-height: 600px)";

/// The media query the phone layout watches: on Capacitor any coarse
/// pointer counts as a phone.
pub fn phone_layout_query(is_capacitor: bool) -> String {
    if is_capacitor {
        format!("(any-pointer: coarse), {PHONE_LAYOUT_QUERY}")
    } else {
        PHONE_LAYOUT_QUERY.to_string()
    }
}

/// A local date like the component's `makeDate`: months and days out of
/// range roll over, and years 0 to 99 stay themselves.
pub fn make_date(year: i64, month: i64, day: i64) -> Date {
    let total_months = year * 12 + month;
    let year = total_months.div_euclid(12);
    let month = total_months.rem_euclid(12);
    civil_from_days(days_from_civil(year, month + 1, 1) + day - 1)
}

/// `parseDateKey`: a `YYYY-MM-DD` key's day, or `None` for anything
/// else, including days that roll over such as February 30.
pub fn parse_date_key(key: &str) -> Option<Date> {
    let bytes = key.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let digits = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = &key[range];
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    };
    let (year, month, day) = (digits(0..4)?, digits(5..7)?, digits(8..10)?);
    let date = make_date(year, month - 1, day);
    (date.month == month - 1 && date.day == day).then_some(date)
}

/// JS `String(value).padStart(width, '0')`.
fn pad_start(value: i64, width: usize) -> String {
    let text = value.to_string();
    if text.len() >= width {
        text
    } else {
        format!("{}{text}", "0".repeat(width - text.len()))
    }
}

/// `toDateKey`: the `YYYY-MM-DD` key of a day. Years past 9999 keep
/// their extra digits and negative years pad before the sign, as
/// `padStart` does in the source.
pub fn to_date_key(date: Date) -> String {
    format!(
        "{}-{}-{}",
        pad_start(date.year, 4),
        pad_start(date.month + 1, 2),
        pad_start(date.day, 2)
    )
}

/// `addDays`.
pub fn add_days(date: Date, days: i64) -> Date {
    civil_from_days(days_from_civil(date.year, date.month + 1, date.day) + days)
}

/// `Date.getDay()`: 0 for Sunday through 6 for Saturday.
pub fn day_of_week(date: Date) -> i64 {
    // 1970-01-01 was a Thursday (4).
    (days_from_civil(date.year, date.month + 1, date.day) + 4).rem_euclid(7)
}

/// `startOfWeek` for a week starting on `week_start` (0 for Sunday).
pub fn start_of_week(date: Date, week_start: i64) -> Date {
    add_days(date, -((day_of_week(date) - week_start + 7) % 7))
}

/// The seven days whose weekday names head the grid, in order. The
/// source anchors on 2024-01-10; the caller formats narrow and long
/// names for each.
pub fn weekday_dates(week_start: i64) -> [Date; 7] {
    let first = start_of_week(make_date(2024, 0, 10), week_start);
    std::array::from_fn(|index| add_days(first, index as i64))
}

/// `props.min || null` and `props.max || null`: an empty bound is no
/// bound.
pub fn bound_key(bound: Option<&str>) -> Option<&str> {
    bound.filter(|value| !value.is_empty())
}

/// `isOutOfRange`: keys compare in calendar order as strings. A key
/// whose year is not four digits, or that sorts before `0001`, is out
/// of range, as is one outside the bounds.
pub fn is_out_of_range(key: &str, min: Option<&str>, max: Option<&str>) -> bool {
    let bytes = key.as_bytes();
    let four_digit_year =
        bytes.len() >= 5 && bytes[..4].iter().all(|b| b.is_ascii_digit()) && bytes[4] == b'-';
    !four_digit_year
        || key < "0001"
        || min.is_some_and(|min| key < min)
        || max.is_some_and(|max| key > max)
}

/// `isMonthOutOfRange`: the whole month lies past a bound. `month`
/// counts from 0 and may roll into a neighbouring year, as the source
/// passes `month + direction` unclamped.
pub fn is_month_out_of_range(year: i64, month: i64, min: Option<&str>, max: Option<&str>) -> bool {
    max.is_some_and(|max| to_date_key(make_date(year, month, 1)).as_str() > max)
        || min.is_some_and(|min| to_date_key(make_date(year, month + 1, 0)).as_str() < min)
}

/// Which calendar the popup shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Days,
    Months,
}

impl View {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Days => "days",
            Self::Months => "months",
        }
    }
}

/// The view the picker opens on.
pub const INITIAL_VIEW: View = View::Days;

/// `canStep`: stepping by `direction` months (day view) or years
/// (month view) stays within the years date keys can hold and reaches
/// a month that is not wholly out of range.
pub fn can_step(
    view: View,
    view_date: Date,
    direction: i64,
    min: Option<&str>,
    max: Option<&str>,
) -> bool {
    if view == View::Months {
        let next_year = view_date.year + direction;
        return (MIN_YEAR..=MAX_YEAR).contains(&next_year)
            && (0..12).any(|month| !is_month_out_of_range(next_year, month, min, max));
    }
    let next = make_date(view_date.year, view_date.month + direction, 1);
    (MIN_YEAR..=MAX_YEAR).contains(&next.year)
        && !is_month_out_of_range(view_date.year, view_date.month + direction, min, max)
}

/// The same day of another month, or that month's last day when it is
/// shorter (`moveInMonth`). `month` is any day of the target month.
pub fn move_in_month(date: Date, month: Date) -> Date {
    let last_day = make_date(month.year, month.month + 1, 0).day;
    make_date(month.year, month.month, date.day.min(last_day))
}

/// Keeps a date within the years that date keys can hold (`clampDate`).
pub fn clamp_date(date: Date) -> Date {
    if date.year < MIN_YEAR {
        make_date(MIN_YEAR, 0, 1)
    } else if date.year > MAX_YEAR {
        make_date(MAX_YEAR, 11, 31)
    } else {
        date
    }
}

/// Keeps a key within the bounds, or the full key range (`clampKey`).
pub fn clamp_key(key: &str, min: Option<&str>, max: Option<&str>) -> String {
    let first = min
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}-01-01", pad_start(MIN_YEAR, 4)));
    let last = max
        .map(str::to_string)
        .unwrap_or_else(|| format!("{MAX_YEAR}-12-31"));
    if key < first.as_str() {
        first
    } else if key > last.as_str() {
        last
    } else {
        key.to_string()
    }
}

/// What `step` changes: the new first day on screen, and in the day
/// view the newly focused key (the same day of the new month, clamped
/// into range).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepOutcome {
    pub view_date: Date,
    pub focused_key: Option<String>,
}

/// `step` by `direction` months or years, per the view.
pub fn step(
    view: View,
    view_date: Date,
    focused_key: &str,
    direction: i64,
    min: Option<&str>,
    max: Option<&str>,
) -> StepOutcome {
    let next_view_date = match view {
        View::Months => make_date(view_date.year + direction, 0, 1),
        View::Days => make_date(view_date.year, view_date.month + direction, 1),
    };
    let focused_key = (view == View::Days).then(|| {
        let focused = parse_date_key(focused_key).unwrap_or(next_view_date);
        clamp_key(
            &to_date_key(clamp_date(move_in_month(focused, next_view_date))),
            min,
            max,
        )
    });
    StepOutcome {
        view_date: next_view_date,
        focused_key,
    }
}

/// What `toggleView` does when the calendar title is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleOutcome {
    /// From the month view: choose the focused day's month.
    ChooseMonth { month: i64 },
    /// From the day view: show the month view for the year on screen
    /// and focus the focused day's month.
    ShowMonths { view_date: Date, focus_month: i64 },
}

/// `toggleView`, given the focused day.
pub fn toggle_view(view: View, view_date: Date, focused: Date) -> ToggleOutcome {
    match view {
        View::Months => ToggleOutcome::ChooseMonth {
            month: focused.month,
        },
        View::Days => ToggleOutcome::ShowMonths {
            view_date: make_date(view_date.year, 0, 1),
            focus_month: focused.month,
        },
    }
}

/// The day `chooseMonth` shows: the focused day moved into the chosen
/// month of the year on screen.
pub fn choose_month(view_date: Date, focused: Date, month: i64) -> Date {
    move_in_month(focused, make_date(view_date.year, month, 1))
}

/// Which month button `focusMonth` focuses: the wanted month when it is
/// enabled, else the first enabled one, else none.
pub fn focus_month_target(months: &[MonthCell; 12], wanted: i64) -> Option<i64> {
    months
        .iter()
        .find(|cell| cell.index == wanted && !cell.disabled)
        .or_else(|| months.iter().find(|cell| !cell.disabled))
        .map(|cell| cell.index)
}

/// What `showMonth` settles on: the clamped key to focus and the first
/// day of the month to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShowOutcome {
    pub focused_key: String,
    pub view_date: Date,
}

/// `showMonth` without the DOM focus: clamp the day into range, and
/// move the view only when its month is not already on screen.
pub fn show_month(
    date: Date,
    view_date: Date,
    min: Option<&str>,
    max: Option<&str>,
) -> ShowOutcome {
    let key = clamp_key(&to_date_key(clamp_date(date)), min, max);
    let shown = parse_date_key(&key).unwrap_or(view_date);
    let view_date = if shown.year != view_date.year || shown.month != view_date.month {
        make_date(shown.year, shown.month, 1)
    } else {
        view_date
    };
    ShowOutcome {
        focused_key: key,
        view_date,
    }
}

/// One day cell of the grid; the caller formats its number and label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayCell {
    pub key: String,
    pub date: Date,
    pub outside: bool,
    pub selected: bool,
    pub today: bool,
    pub disabled: bool,
}

/// The six-week grid (`weeks`) for the month of `view_date`.
pub fn weeks(
    view_date: Date,
    week_start: i64,
    value: &str,
    today_key: &str,
    min: Option<&str>,
    max: Option<&str>,
) -> [[DayCell; 7]; GRID_WEEKS] {
    let first = start_of_week(view_date, week_start);
    std::array::from_fn(|week| {
        std::array::from_fn(|weekday| {
            let date = add_days(first, (week * 7 + weekday) as i64);
            let key = to_date_key(date);
            DayCell {
                outside: date.month != view_date.month,
                selected: key == value,
                today: key == today_key,
                disabled: is_out_of_range(&key, min, max),
                key,
                date,
            }
        })
    })
}

/// One month cell of the month view; the caller formats its names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonthCell {
    pub index: i64,
    pub selected: bool,
    pub current: bool,
    pub disabled: bool,
}

/// The twelve months (`months`) of the year of `view_date`.
pub fn months(
    view_date: Date,
    selected: Option<Date>,
    today: Date,
    min: Option<&str>,
    max: Option<&str>,
) -> [MonthCell; 12] {
    let year = view_date.year;
    std::array::from_fn(|index| {
        let index = index as i64;
        MonthCell {
            index,
            selected: selected.is_some_and(|date| date.year == year && date.month == index),
            current: today.year == year && today.month == index,
            disabled: is_month_out_of_range(year, index, min, max),
        }
    })
}

/// What `select` does with a chosen key (`''` clears).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectOutcome {
    /// Out of range: nothing happens, the picker stays open.
    Ignored,
    /// Close, emitting `change` first when the value differs.
    Close { emit: Option<String> },
}

/// `select`.
pub fn select(key: &str, value: &str, min: Option<&str>, max: Option<&str>) -> SelectOutcome {
    if !key.is_empty() && is_out_of_range(key, min, max) {
        return SelectOutcome::Ignored;
    }
    SelectOutcome::Close {
        emit: (key != value).then(|| key.to_string()),
    }
}

/// What choosing a day cell does (`chooseDay`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChooseDayOutcome {
    /// A disabled day only takes the focus, or the closest day that
    /// can: show its month with focus moved.
    Focus(Date),
    Select(SelectOutcome),
}

/// `chooseDay`.
pub fn choose_day(
    cell: &DayCell,
    value: &str,
    min: Option<&str>,
    max: Option<&str>,
) -> ChooseDayOutcome {
    if cell.disabled {
        ChooseDayOutcome::Focus(cell.date)
    } else {
        ChooseDayOutcome::Select(select(&cell.key, value, min, max))
    }
}

/// Whether `openPicker` proceeds: not while disabled, and not while a
/// settings overlay covers the picker.
pub fn can_open(disabled: bool, settings_overlay_active: bool) -> bool {
    !disabled && settings_overlay_active
}

/// The day `openPicker` shows first: the selected day, or today.
pub fn initial_focus_day(selected: Option<Date>, today: Date) -> Date {
    selected.unwrap_or(today)
}

/// What `closePicker` changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloseOutcome {
    /// Whether anything closed at all.
    pub closed: bool,
    /// Phone sheets stay rendered until their closing animation ends.
    pub rendered: bool,
    /// Whether focus returns to the trigger.
    pub restore_focus: bool,
}

/// `closePicker`.
pub fn close_picker(
    open: bool,
    phone_layout: bool,
    restore_focus: bool,
    settings_overlay_active: bool,
) -> CloseOutcome {
    if !open {
        return CloseOutcome {
            closed: false,
            rendered: phone_layout,
            restore_focus: false,
        };
    }
    CloseOutcome {
        closed: true,
        rendered: phone_layout,
        restore_focus: restore_focus && settings_overlay_active,
    }
}

/// Alt+Down and Alt+Up open date fields, as they do selects
/// (`handleTriggerKeydown`). Returns whether the key opens the picker
/// (and is prevented).
pub fn trigger_key_opens(key: &str, alt_key: bool, open: bool) -> bool {
    (key == "ArrowDown" || key == "ArrowUp") && alt_key && !open
}

/// The modifier keys a grid keydown carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GridKeyModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub meta: bool,
    pub alt: bool,
}

/// The day a grid key moves focus to (`handleGridKeydown`), or `None`
/// when the key is not a navigation key or a modifier is held. The
/// caller prevents the default and shows the returned day when there
/// is one.
pub fn grid_key_target(
    key: &str,
    focused: Option<Date>,
    week_start: i64,
    rtl: bool,
    modifiers: GridKeyModifiers,
) -> Option<Date> {
    let date = focused?;
    if modifiers.ctrl || modifiers.meta || modifiers.alt {
        return None;
    }
    match key {
        "ArrowLeft" => Some(add_days(date, if rtl { 1 } else { -1 })),
        "ArrowRight" => Some(add_days(date, if rtl { -1 } else { 1 })),
        "ArrowUp" => Some(add_days(date, -7)),
        "ArrowDown" => Some(add_days(date, 7)),
        "Home" => Some(start_of_week(date, week_start)),
        "End" => Some(add_days(start_of_week(date, week_start), 6)),
        "PageUp" | "PageDown" => {
            let offset =
                (if key == "PageUp" { -1 } else { 1 }) * if modifiers.shift { 12 } else { 1 };
            Some(move_in_month(
                date,
                make_date(date.year, date.month + offset, 1),
            ))
        }
        _ => None,
    }
}

/// Whether a press outside closes the picker (`handleOutsidePress`):
/// never on the phone layout, and not for presses inside the root or
/// the popup. `target_is_node` mirrors the source's `instanceof Node`.
pub fn outside_press_closes(
    phone_layout: bool,
    target_is_node: bool,
    inside_root: bool,
    inside_popup: bool,
) -> bool {
    !phone_layout && !(target_is_node && (inside_root || inside_popup))
}

/// Whether focus leaving closes the picker (`handleFocusOut`). With no
/// new target, focus left with a day the next month replaced, or left
/// the window, and the picker stays open.
pub fn focus_out_closes(
    phone_layout: bool,
    open: bool,
    has_related_target: bool,
    inside_root: bool,
    inside_popup: bool,
) -> bool {
    !phone_layout && open && has_related_target && !inside_root && !inside_popup
}

/// Whether Tab is trapped inside the calendar (`handlePopupKeydown`):
/// everywhere but the phone layout.
pub fn traps_tab(phone_layout: bool) -> bool {
    !phone_layout
}

/// Whether a placement result is still applied (`updatePosition`): the
/// latest request, with the picker still open.
pub fn placement_applies(request: u64, latest_request: u64, open: bool) -> bool {
    request == latest_request && open
}

/// The CSS anchor name for the popup.
pub fn popup_anchor(id: &str) -> String {
    format!("--date-picker-{id}")
}

/// The dialog element's id.
pub fn dialog_id(id: &str) -> String {
    format!("{id}-dialog")
}

/// The label element's id.
pub fn label_id(id: &str) -> String {
    format!("{id}-label")
}

/// The value element's id.
pub fn value_id(id: &str) -> String {
    format!("{id}-value")
}

/// The calendar title button's id.
pub fn title_id(id: &str) -> String {
    format!("{id}-title")
}

/// The trigger's `aria-controls`: the dialog while open, absent
/// otherwise.
pub fn aria_controls(id: &str, open: bool) -> Option<String> {
    open.then(|| dialog_id(id))
}

/// The trigger's `aria-invalid`: `invalid || null`.
pub fn aria_invalid(invalid: bool) -> Option<bool> {
    invalid.then_some(true)
}

/// The trigger's anchor style: set while rendered off the phone
/// layout.
pub fn trigger_anchor_name(id: &str, rendered: bool, phone_layout: bool) -> Option<String> {
    (rendered && !phone_layout).then(|| popup_anchor(id))
}

/// Whether the field shows the empty label instead of a formatted day.
pub fn shows_empty_label(selected: Option<Date>) -> bool {
    selected.is_none()
}

/// The Clear action is disabled while no day is chosen (`!value`).
pub fn clear_disabled(value: &str) -> bool {
    value.is_empty()
}

/// The Today action is disabled when today is out of range.
pub fn today_disabled(today_key: &str, min: Option<&str>, max: Option<&str>) -> bool {
    is_out_of_range(today_key, min, max)
}

/// A day cell's `tabindex`: the focused day is the grid's one tab stop.
pub fn day_tab_index(key: &str, focused_key: &str) -> i64 {
    if key == focused_key {
        0
    } else {
        -1
    }
}

/// A day cell's `aria-current`: `date` for today, absent otherwise.
pub fn day_aria_current(today: bool) -> Option<&'static str> {
    today.then_some("date")
}

/// A day cell's `aria-disabled`: `disabled || null`.
pub fn day_aria_disabled(disabled: bool) -> Option<bool> {
    disabled.then_some(true)
}

/// The popup's role and label: a dialog off the phone layout, plain on
/// it.
pub fn popup_role(phone_layout: bool) -> Option<&'static str> {
    (!phone_layout).then_some("dialog")
}

/// The popup's class for the layout.
pub fn popup_class(phone_layout: bool) -> &'static str {
    if phone_layout {
        "phoneCalendar"
    } else {
        "selectDropdown"
    }
}

// Howard Hinnant's civil calendar algorithms, proleptic Gregorian like JS.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> Date {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    Date {
        year,
        month: month - 1,
        day,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i64, month: i64, day: i64) -> Date {
        Date { year, month, day }
    }

    #[test]
    fn phone_query_adds_coarse_pointers_on_capacitor() {
        assert_eq!(
            phone_layout_query(false),
            "(max-width: 600px), (max-height: 600px)"
        );
        assert_eq!(
            phone_layout_query(true),
            "(any-pointer: coarse), (max-width: 600px), (max-height: 600px)"
        );
    }

    #[test]
    fn make_date_rolls_over_and_keeps_small_years() {
        assert_eq!(make_date(2026, 11, 22), date(2026, 11, 22));
        assert_eq!(make_date(99, 0, 1), date(99, 0, 1));
        assert_eq!(make_date(2026, 12, 1), date(2027, 0, 1));
        assert_eq!(make_date(2026, -1, 1), date(2025, 11, 1));
        assert_eq!(make_date(2026, 2, 0), date(2026, 1, 28));
        assert_eq!(make_date(2024, 2, 0), date(2024, 1, 29));
    }

    #[test]
    fn date_keys_round_trip_with_js_padding() {
        assert_eq!(to_date_key(date(2026, 11, 22)), "2026-12-22");
        assert_eq!(to_date_key(date(99, 0, 1)), "0099-01-01");
        assert_eq!(to_date_key(date(10000, 0, 1)), "10000-01-01");
        // `String(-1).padStart(4, '0')` pads before the sign.
        assert_eq!(to_date_key(date(-1, 0, 1)), "00-1-01-01");
        assert_eq!(parse_date_key("2026-12-22"), Some(date(2026, 11, 22)));
        assert_eq!(parse_date_key("2024-02-29"), Some(date(2024, 1, 29)));
        for key in [
            "2026-02-29",
            "2026-13-01",
            "2026-1-01",
            "",
            "2026-12-22T00:00",
        ] {
            assert_eq!(parse_date_key(key), None, "{key}");
        }
    }

    #[test]
    fn weekday_math_matches_the_calendar() {
        // 2026-12-22 is a Tuesday.
        assert_eq!(day_of_week(date(2026, 11, 22)), 2);
        assert_eq!(day_of_week(date(1970, 0, 1)), 4);
        assert_eq!(add_days(date(2026, 11, 31), 1), date(2027, 0, 1));
        assert_eq!(add_days(date(2026, 0, 1), -1), date(2025, 11, 31));
        // Monday-start week containing Tuesday 2026-12-22.
        assert_eq!(start_of_week(date(2026, 11, 22), 1), date(2026, 11, 21));
        assert_eq!(start_of_week(date(2026, 11, 22), 0), date(2026, 11, 20));
        // Already the first day: no move.
        assert_eq!(start_of_week(date(2026, 11, 21), 1), date(2026, 11, 21));
        let weekdays = weekday_dates(1);
        assert_eq!(day_of_week(weekdays[0]), 1);
        assert_eq!(day_of_week(weekdays[6]), 0);
        assert_eq!(weekday_dates(0)[0], date(2024, 0, 7));
    }

    #[test]
    fn out_of_range_compares_keys_as_strings() {
        assert!(!is_out_of_range("2026-12-22", None, None));
        assert!(is_out_of_range("2026-12-22", Some("2026-12-23"), None));
        assert!(is_out_of_range("2026-12-22", None, Some("2026-12-21")));
        assert!(!is_out_of_range(
            "2026-12-22",
            Some("2026-12-22"),
            Some("2026-12-22")
        ));
        // Years keys cannot hold, in the shapes `toDateKey` makes.
        assert!(is_out_of_range("10000-01-01", None, None));
        assert!(is_out_of_range("00-1-01-01", None, None));
        assert!(is_out_of_range("0000-01-01", None, None));
        assert!(!is_out_of_range("0001-01-01", None, None));
        assert!(!is_out_of_range("9999-12-31", None, None));
        assert!(is_out_of_range("", None, None));
        assert_eq!(bound_key(Some("")), None);
        assert_eq!(bound_key(None), None);
        assert_eq!(bound_key(Some("2026-01-01")), Some("2026-01-01"));
    }

    #[test]
    fn month_out_of_range_needs_the_whole_month_past_a_bound() {
        // December 2026 against a mid-month bound still has days inside.
        assert!(!is_month_out_of_range(2026, 11, Some("2026-12-15"), None));
        assert!(!is_month_out_of_range(2026, 11, None, Some("2026-12-15")));
        assert!(is_month_out_of_range(2026, 10, Some("2026-12-01"), None));
        assert!(is_month_out_of_range(2027, 0, None, Some("2026-12-31")));
        // Unclamped months roll into the next year, as `canStep` passes.
        assert!(is_month_out_of_range(2026, 12, None, Some("2026-12-31")));
        assert!(!is_month_out_of_range(2026, 12, None, Some("2027-01-01")));
        assert!(!is_month_out_of_range(2026, 11, None, None));
    }

    #[test]
    fn can_step_stops_at_key_years_and_bounds() {
        let dec = date(2026, 11, 1);
        assert!(can_step(View::Days, dec, 1, None, None));
        assert!(can_step(View::Days, dec, -1, None, None));
        assert!(!can_step(View::Days, dec, 1, None, Some("2026-12-31")));
        assert!(!can_step(View::Days, date(9999, 11, 1), 1, None, None));
        assert!(!can_step(View::Days, date(1, 0, 1), -1, None, None));
        assert!(can_step(View::Months, dec, 1, None, None));
        assert!(!can_step(View::Months, date(9999, 0, 1), 1, None, None));
        assert!(!can_step(View::Months, date(1, 0, 1), -1, None, None));
        // A year whose every month is past the max cannot be stepped to.
        assert!(!can_step(View::Months, dec, 1, None, Some("2026-06-30")));
        assert!(can_step(View::Months, dec, 1, None, Some("2027-01-01")));
    }

    #[test]
    fn move_clamp_and_step_keep_the_day_in_range() {
        assert_eq!(
            move_in_month(date(2026, 0, 31), date(2026, 1, 1)),
            date(2026, 1, 28)
        );
        assert_eq!(
            move_in_month(date(2024, 0, 31), date(2024, 1, 1)),
            date(2024, 1, 29)
        );
        assert_eq!(clamp_date(date(0, 5, 1)), date(1, 0, 1));
        assert_eq!(clamp_date(date(10000, 0, 1)), date(9999, 11, 31));
        assert_eq!(clamp_date(date(2026, 11, 22)), date(2026, 11, 22));
        assert_eq!(clamp_key("2020-01-01", None, None), "2020-01-01");
        assert_eq!(clamp_key("0000-06-01", None, None), "0001-01-01");
        // String order puts "10000-..." before "9999-...", so a five-digit
        // year key passes through unchanged; `clamp_date` is what keeps
        // real dates inside the range before keys are made.
        assert_eq!(clamp_key("10000-01-01", None, None), "10000-01-01");
        assert_eq!(
            clamp_key("2020-01-01", Some("2021-03-04"), None),
            "2021-03-04"
        );

        let stepped = step(View::Days, date(2026, 11, 1), "2026-12-31", 1, None, None);
        assert_eq!(stepped.view_date, date(2027, 0, 1));
        assert_eq!(stepped.focused_key.as_deref(), Some("2027-01-31"));
        // The focused day clamps to the bound after moving.
        let bounded = step(
            View::Days,
            date(2026, 11, 1),
            "2026-12-31",
            1,
            None,
            Some("2027-01-15"),
        );
        assert_eq!(bounded.focused_key.as_deref(), Some("2027-01-15"));
        let year_step = step(
            View::Months,
            date(2026, 11, 1),
            "2026-12-31",
            -1,
            None,
            None,
        );
        assert_eq!(year_step.view_date, date(2025, 0, 1));
        assert_eq!(year_step.focused_key, None);
    }

    #[test]
    fn toggle_and_choose_month_follow_the_focused_day() {
        let focused = date(2026, 11, 22);
        assert_eq!(
            toggle_view(View::Days, date(2026, 11, 1), focused),
            ToggleOutcome::ShowMonths {
                view_date: date(2026, 0, 1),
                focus_month: 11,
            }
        );
        assert_eq!(
            toggle_view(View::Months, date(2026, 0, 1), focused),
            ToggleOutcome::ChooseMonth { month: 11 }
        );
        assert_eq!(INITIAL_VIEW.as_str(), "days");
        assert_eq!(View::Months.as_str(), "months");
        assert_eq!(
            choose_month(date(2026, 0, 1), date(2026, 0, 31), 1),
            date(2026, 1, 28)
        );
    }

    #[test]
    fn focus_month_falls_back_to_the_first_enabled() {
        let cells = months(
            date(2026, 0, 1),
            None,
            date(2026, 11, 22),
            Some("2026-06-01"),
            None,
        );
        assert_eq!(focus_month_target(&cells, 11), Some(11));
        assert_eq!(focus_month_target(&cells, 0), Some(5));
        let none = months(
            date(2026, 0, 1),
            None,
            date(2026, 11, 22),
            Some("2027-01-01"),
            None,
        );
        assert_eq!(focus_month_target(&none, 0), None);
    }

    #[test]
    fn show_month_clamps_and_moves_the_view_only_across_months() {
        let shown = show_month(date(2026, 11, 22), date(2026, 11, 1), None, None);
        assert_eq!(shown.focused_key, "2026-12-22");
        assert_eq!(shown.view_date, date(2026, 11, 1));
        let moved = show_month(date(2027, 0, 5), date(2026, 11, 1), None, None);
        assert_eq!(moved.view_date, date(2027, 0, 1));
        let clamped = show_month(
            date(2020, 0, 1),
            date(2026, 11, 1),
            Some("2026-12-10"),
            None,
        );
        assert_eq!(clamped.focused_key, "2026-12-10");
        assert_eq!(clamped.view_date, date(2026, 11, 1));
    }

    #[test]
    fn weeks_grid_marks_outside_selected_today_and_disabled() {
        let grid = weeks(
            date(2026, 11, 1),
            1,
            "2026-12-22",
            "2026-12-22",
            Some("2026-12-10"),
            None,
        );
        assert_eq!(grid.len(), 6);
        // December 2026 starts on a Tuesday; Monday-start leads with Nov 30.
        assert_eq!(grid[0][0].date, date(2026, 10, 30));
        assert!(grid[0][0].outside);
        assert!(grid[0][0].disabled);
        let chosen = &grid[3][1];
        assert_eq!(chosen.key, "2026-12-22");
        assert!(chosen.selected);
        assert!(chosen.today);
        assert!(!chosen.outside);
        assert!(!chosen.disabled);
        assert_eq!(grid[5][6].date, date(2027, 0, 10));
    }

    #[test]
    fn months_grid_marks_selected_current_and_disabled() {
        let cells = months(
            date(2026, 5, 1),
            Some(date(2026, 11, 22)),
            date(2026, 11, 22),
            None,
            Some("2026-10-31"),
        );
        assert_eq!(cells.len(), 12);
        assert!(cells[11].selected);
        assert!(cells[11].current);
        assert!(cells[11].disabled);
        assert!(!cells[9].disabled);
        assert!(!cells[0].selected);
        // Another year: nothing selected or current.
        let other = months(
            date(2027, 0, 1),
            Some(date(2026, 11, 22)),
            date(2026, 11, 22),
            None,
            None,
        );
        assert!(other.iter().all(|cell| !cell.selected && !cell.current));
    }

    #[test]
    fn select_emits_only_on_change_and_ignores_out_of_range() {
        assert_eq!(
            select("2026-12-22", "", None, None),
            SelectOutcome::Close {
                emit: Some("2026-12-22".to_string())
            }
        );
        assert_eq!(
            select("2026-12-22", "2026-12-22", None, None),
            SelectOutcome::Close { emit: None }
        );
        // Clearing always closes, even past a bound.
        assert_eq!(
            select("", "2026-12-22", Some("2027-01-01"), None),
            SelectOutcome::Close {
                emit: Some(String::new())
            }
        );
        assert_eq!(
            select("2026-12-22", "", Some("2027-01-01"), None),
            SelectOutcome::Ignored
        );

        let disabled = DayCell {
            key: "2026-12-01".to_string(),
            date: date(2026, 11, 1),
            outside: false,
            selected: false,
            today: false,
            disabled: true,
        };
        assert_eq!(
            choose_day(&disabled, "", None, None),
            ChooseDayOutcome::Focus(date(2026, 11, 1))
        );
        let enabled = DayCell {
            disabled: false,
            ..disabled
        };
        assert_eq!(
            choose_day(&enabled, "", None, None),
            ChooseDayOutcome::Select(SelectOutcome::Close {
                emit: Some("2026-12-01".to_string())
            })
        );
    }

    #[test]
    fn open_and_close_follow_disabled_overlay_and_layout() {
        assert!(can_open(false, true));
        assert!(!can_open(true, true));
        assert!(!can_open(false, false));
        assert_eq!(
            initial_focus_day(Some(date(2026, 0, 1)), date(2026, 11, 22)),
            date(2026, 0, 1)
        );
        assert_eq!(
            initial_focus_day(None, date(2026, 11, 22)),
            date(2026, 11, 22)
        );

        let closed = close_picker(true, false, true, true);
        assert!(closed.closed);
        assert!(!closed.rendered);
        assert!(closed.restore_focus);
        // Phone sheets stay rendered for the closing animation.
        assert!(close_picker(true, true, false, true).rendered);
        // No focus restore under a settings overlay.
        assert!(!close_picker(true, false, true, false).restore_focus);
        assert!(!close_picker(false, false, true, true).closed);
    }

    #[test]
    fn trigger_and_grid_keys_move_like_the_source() {
        assert!(trigger_key_opens("ArrowDown", true, false));
        assert!(trigger_key_opens("ArrowUp", true, false));
        assert!(!trigger_key_opens("ArrowDown", false, false));
        assert!(!trigger_key_opens("ArrowDown", true, true));
        assert!(!trigger_key_opens("Enter", true, false));

        let focused = Some(date(2026, 11, 22));
        let target = |key: &str, rtl: bool, shift: bool| {
            grid_key_target(
                key,
                focused,
                1,
                rtl,
                GridKeyModifiers {
                    shift,
                    ..GridKeyModifiers::default()
                },
            )
        };
        assert_eq!(target("ArrowLeft", false, false), Some(date(2026, 11, 21)));
        assert_eq!(target("ArrowLeft", true, false), Some(date(2026, 11, 23)));
        assert_eq!(target("ArrowRight", true, false), Some(date(2026, 11, 21)));
        assert_eq!(target("ArrowUp", false, false), Some(date(2026, 11, 15)));
        assert_eq!(target("ArrowDown", false, false), Some(date(2026, 11, 29)));
        assert_eq!(target("Home", false, false), Some(date(2026, 11, 21)));
        assert_eq!(target("End", false, false), Some(date(2026, 11, 27)));
        assert_eq!(target("PageDown", false, false), Some(date(2027, 0, 22)));
        assert_eq!(target("PageUp", false, true), Some(date(2025, 11, 22)));
        assert_eq!(target("Enter", false, false), None);
        // Modifiers and a missing focus leave the key alone.
        assert_eq!(
            grid_key_target(
                "ArrowLeft",
                focused,
                1,
                false,
                GridKeyModifiers {
                    ctrl: true,
                    ..GridKeyModifiers::default()
                }
            ),
            None
        );
        assert_eq!(
            grid_key_target("ArrowLeft", None, 1, false, GridKeyModifiers::default()),
            None
        );
        // Page keys clamp the day into a shorter month.
        assert_eq!(
            grid_key_target(
                "PageDown",
                Some(date(2026, 0, 31)),
                1,
                false,
                GridKeyModifiers::default()
            ),
            Some(date(2026, 1, 28))
        );
    }

    #[test]
    fn outside_press_and_focus_out_close_only_where_the_source_does() {
        assert!(outside_press_closes(false, true, false, false));
        assert!(!outside_press_closes(false, true, true, false));
        assert!(!outside_press_closes(false, true, false, true));
        // A non-node target closes even though it is inside nothing.
        assert!(outside_press_closes(false, false, true, true));
        assert!(!outside_press_closes(true, true, false, false));

        assert!(focus_out_closes(false, true, true, false, false));
        assert!(!focus_out_closes(false, true, false, false, false));
        assert!(!focus_out_closes(false, true, true, true, false));
        assert!(!focus_out_closes(true, true, true, false, false));
        assert!(!focus_out_closes(false, false, true, false, false));

        assert!(traps_tab(false));
        assert!(!traps_tab(true));
        assert!(placement_applies(3, 3, true));
        assert!(!placement_applies(2, 3, true));
        assert!(!placement_applies(3, 3, false));
    }

    #[test]
    fn ids_and_aria_attributes_match_the_template() {
        assert_eq!(popup_anchor("v1"), "--date-picker-v1");
        assert_eq!(dialog_id("v1"), "v1-dialog");
        assert_eq!(label_id("v1"), "v1-label");
        assert_eq!(value_id("v1"), "v1-value");
        assert_eq!(title_id("v1"), "v1-title");
        assert_eq!(aria_controls("v1", true).as_deref(), Some("v1-dialog"));
        assert_eq!(aria_controls("v1", false), None);
        assert_eq!(aria_invalid(true), Some(true));
        assert_eq!(aria_invalid(false), None);
        assert_eq!(
            trigger_anchor_name("v1", true, false).as_deref(),
            Some("--date-picker-v1")
        );
        assert_eq!(trigger_anchor_name("v1", true, true), None);
        assert_eq!(trigger_anchor_name("v1", false, false), None);
        assert!(shows_empty_label(None));
        assert!(!shows_empty_label(Some(date(2026, 11, 22))));
        assert!(clear_disabled(""));
        assert!(!clear_disabled("2026-12-22"));
        assert!(today_disabled("2026-12-22", Some("2027-01-01"), None));
        assert!(!today_disabled("2026-12-22", None, None));
        assert_eq!(day_tab_index("2026-12-22", "2026-12-22"), 0);
        assert_eq!(day_tab_index("2026-12-21", "2026-12-22"), -1);
        assert_eq!(day_aria_current(true), Some("date"));
        assert_eq!(day_aria_current(false), None);
        assert_eq!(day_aria_disabled(true), Some(true));
        assert_eq!(day_aria_disabled(false), None);
        assert_eq!(popup_role(false), Some("dialog"));
        assert_eq!(popup_role(true), None);
        assert_eq!(popup_class(true), "phoneCalendar");
        assert_eq!(popup_class(false), "selectDropdown");
        assert_eq!(EMITS, ["change"]);
        assert_eq!(DEFAULT_VALUE, DEFAULT_EMPTY_LABEL);
    }
}
