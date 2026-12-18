//! Календарные даты, моменты со смещением и сведения об источнике и состоянии наблюдения.

use std::{
    cmp::Ordering,
    fmt,
    hash::{Hash, Hasher},
    str::FromStr,
};

const SECONDS_PER_DAY: i64 = 86_400;
const DAYS_BEFORE_UNIX_EPOCH: i64 = days_before_year(1970);
const MIN_UNIX_SECONDS: i64 = -DAYS_BEFORE_UNIX_EPOCH * SECONDS_PER_DAY;
const MAX_UNIX_SECONDS: i64 =
    (days_before_year(10_000) - DAYS_BEFORE_UNIX_EPOCH) * SECONDS_PER_DAY - 1;

/// Причина отклонения даты, момента или идентификатора.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProvenanceError {
    /// Неверная форма или недопустимая календарная дата.
    InvalidDate,
    /// Часы, минуты, секунды или дробная часть вне диапазона.
    InvalidTime,
    /// Смещение от UTC вне диапазона от −23:59 до +23:59.
    InvalidOffset,
    /// Момент выходит за поддерживаемые календарные годы.
    MomentOutOfRange,
    /// Идентификатор пуст или состоит из пробельных символов.
    EmptySourceId,
}

impl fmt::Display for ProvenanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidDate => "недопустимая календарная дата",
            Self::InvalidTime => "недопустимое время суток или дробная часть секунды",
            Self::InvalidOffset => "смещение времени вне диапазона",
            Self::MomentOutOfRange => "момент вне поддерживаемых календарных лет",
            Self::EmptySourceId => "пустой идентификатор источника",
        })
    }
}

impl std::error::Error for ProvenanceError {}

/// Дата григорианского календаря в диапазоне от 0001-01-01 до 9999-12-31.
///
/// Порядок хронологический. В строковом виде используется YYYY-MM-DD.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

impl Date {
    /// Принимает год 1–9999, месяц 1–12 и существующий день месяца от 1.
    ///
    /// # Errors
    ///
    /// Возвращает [`ProvenanceError::InvalidDate`] для несуществующей даты.
    pub fn new(year: u16, month: u8, day: u8) -> Result<Self, ProvenanceError> {
        if !(1..=9999).contains(&year)
            || !(1..=12).contains(&month)
            || !(1..=days_in_month(year, month)).contains(&day)
        {
            return Err(ProvenanceError::InvalidDate);
        }
        Ok(Self { year, month, day })
    }

    /// Возвращает год, месяц и день в календарной нумерации от 1.
    pub fn components(self) -> (u16, u8, u8) {
        (self.year, self.month, self.day)
    }

    fn unix_day(self) -> i64 {
        // Число дней до первого числа каждого месяца в обычном году.
        let month_starts = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
        let leap_day = i64::from(self.month > 2 && is_leap(self.year));
        days_before_year(i64::from(self.year)) - DAYS_BEFORE_UNIX_EPOCH
            + month_starts[usize::from(self.month - 1)]
            + leap_day
            + i64::from(self.day - 1)
    }

    fn from_unix_day(unix_day: i64) -> Self {
        let calendar_day = unix_day + DAYS_BEFORE_UNIX_EPOCH;
        // Вызывается для проверенного диапазона. Ищем последний год,
        // первый день которого не позже заданного дня.
        let (mut year, mut next_year) = (1, 10_000);
        while year + 1 < next_year {
            let middle = (year + next_year) / 2;
            if days_before_year(i64::from(middle)) <= calendar_day {
                year = middle;
            } else {
                next_year = middle;
            }
        }
        let mut day = calendar_day - days_before_year(i64::from(year)) + 1;
        let mut month = 1;
        while day > i64::from(days_in_month(year, month)) {
            day -= i64::from(days_in_month(year, month));
            month += 1;
        }
        Self {
            year,
            month,
            day: day as u8,
        }
    }
}

impl FromStr for Date {
    type Err = ProvenanceError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let invalid = ProvenanceError::InvalidDate;
        let (year, rest) = input.split_once('-').ok_or(invalid)?;
        let (month, day) = rest.split_once('-').ok_or(invalid)?;
        if year.len() != 4
            || month.len() != 2
            || day.len() != 2
            || !year
                .bytes()
                .chain(month.bytes())
                .chain(day.bytes())
                .all(|byte| byte.is_ascii_digit())
        {
            return Err(invalid);
        }
        Self::new(
            year.parse().map_err(|_| invalid)?,
            month.parse().map_err(|_| invalid)?,
            day.parse().map_err(|_| invalid)?,
        )
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

const fn days_before_year(year: i64) -> i64 {
    let previous_year = year - 1;
    365 * previous_year + previous_year / 4 - previous_year / 100 + previous_year / 400
}

fn is_leap(year: u16) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Момент с наносекундной точностью и исходным смещением в минутах от UTC.
///
/// Равенство, хеширование и порядок используют только момент на шкале UTC.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    unix_seconds: i64,
    nanosecond: u32,
    offset_minutes: i16,
}

impl Moment {
    /// Создаёт момент из местной даты, времени и фиксированного смещения от UTC.
    ///
    /// Часы 0–23, минуты и секунды 0–59, наносекунды 0–999 999 999.
    /// Положительное смещение означает, что местное время опережает UTC.
    ///
    /// # Errors
    ///
    /// Возвращает [`ProvenanceError::InvalidTime`] для недопустимого времени, включая
    /// секунду координации, [`ProvenanceError::InvalidOffset`] для смещения вне
    /// −1439…1439 минут и [`ProvenanceError::MomentOutOfRange`], если год в UTC
    /// выходит за пределы 1–9999.
    pub fn new(
        date: Date,
        hour: u8,
        minute: u8,
        second: u8,
        nanosecond: u32,
        offset_minutes: i16,
    ) -> Result<Self, ProvenanceError> {
        if hour > 23 || minute > 59 || second > 59 {
            return Err(ProvenanceError::InvalidTime);
        }
        if !(-1439..=1439).contains(&offset_minutes) {
            return Err(ProvenanceError::InvalidOffset);
        }
        let local_seconds = date.unix_day() * SECONDS_PER_DAY
            + i64::from(hour) * 3600
            + i64::from(minute) * 60
            + i64::from(second);
        let mut moment =
            Self::from_unix_timestamp(local_seconds - i64::from(offset_minutes) * 60, nanosecond)?;
        moment.offset_minutes = offset_minutes;
        Ok(moment)
    }

    /// Создаёт момент в UTC из целых секунд Unix и наносекунд внутри секунды.
    ///
    /// Секунды округлены вниз, дробная часть неотрицательна. Например,
    /// `(-1, 500_000_000)` соответствует половине секунды до начала эпохи.
    ///
    /// # Errors
    ///
    /// Возвращает [`ProvenanceError::InvalidTime`] при дробной части от миллиарда
    /// наносекунд, [`ProvenanceError::MomentOutOfRange`] при годе вне 1–9999.
    pub fn from_unix_timestamp(seconds: i64, nanosecond: u32) -> Result<Self, ProvenanceError> {
        if nanosecond >= 1_000_000_000 {
            return Err(ProvenanceError::InvalidTime);
        }
        if !(MIN_UNIX_SECONDS..=MAX_UNIX_SECONDS).contains(&seconds) {
            return Err(ProvenanceError::MomentOutOfRange);
        }
        Ok(Self {
            unix_seconds: seconds,
            nanosecond,
            offset_minutes: 0,
        })
    }

    /// Возвращает пару из целых секунд Unix и наносекунд внутри секунды.
    pub fn unix_timestamp(self) -> (i64, u32) {
        (self.unix_seconds, self.nanosecond)
    }

    /// Возвращает исходное смещение от UTC в минутах.
    pub fn offset_minutes(self) -> i16 {
        self.offset_minutes
    }

    /// Возвращает календарную дату в исходном смещении момента.
    pub fn local_date(self) -> Date {
        Date::from_unix_day(self.local_seconds().div_euclid(SECONDS_PER_DAY))
    }

    /// Возвращает местные часы, минуты, секунды и наносекунды в указанном порядке.
    pub fn local_time(self) -> (u8, u8, u8, u32) {
        let seconds = self.local_seconds().rem_euclid(SECONDS_PER_DAY);
        (
            (seconds / 3600) as u8,
            (seconds % 3600 / 60) as u8,
            (seconds % 60) as u8,
            self.nanosecond,
        )
    }

    fn local_seconds(self) -> i64 {
        self.unix_seconds + i64::from(self.offset_minutes) * 60
    }
}

impl PartialEq for Moment {
    fn eq(&self, other: &Self) -> bool {
        self.unix_timestamp() == other.unix_timestamp()
    }
}

impl Eq for Moment {}

impl PartialOrd for Moment {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Moment {
    fn cmp(&self, other: &Self) -> Ordering {
        self.unix_timestamp().cmp(&other.unix_timestamp())
    }
}

impl Hash for Moment {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.unix_timestamp().hash(state);
    }
}

/// Идентификатор поставщика или иного источника с точным сравнением строк.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SourceId(String);

impl SourceId {
    /// Сохраняет идентификатор дословно, включая регистр.
    ///
    /// # Errors
    ///
    /// Возвращает [`ProvenanceError::EmptySourceId`] для пустой или пробельной строки.
    pub fn new(id: impl Into<String>) -> Result<Self, ProvenanceError> {
        let id = id.into();
        if id.trim().is_empty() {
            return Err(ProvenanceError::EmptySourceId);
        }
        Ok(Self(id))
    }

    /// Возвращает исходную строку идентификатора.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Дата или момент публикации с известной точностью.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PublicationTime {
    /// Источник сообщает только календарную дату.
    Date(Date),
    /// Источник сообщает момент, для которого известно смещение.
    Moment(Moment),
}

/// Происхождение наблюдения. Временные поля заполняются независимо.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Provenance {
    /// Поставщик или другой источник наблюдения.
    pub source: SourceId,
    /// Ссылка, ключ записи или иной исходный указатель при наличии.
    pub source_reference: Option<String>,
    /// Торговая дата по календарю источника или торгового режима.
    pub trading_date: Option<Date>,
    /// Момент события, если известен.
    pub event_at: Option<Moment>,
    /// Момент получения данных.
    pub received_at: Moment,
    /// Сведения о публикации, если известны.
    pub published_at: Option<PublicationTime>,
}

/// Состояние значения с сохранением его типа и единиц.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ObservationValue<T> {
    /// Подтверждённое значение, в том числе явный ноль.
    Confirmed(T),
    /// Значение отсутствует или неизвестно.
    Unknown,
    /// Значение вымышленного сценария или оценки.
    Scenario(T),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::values::{Currency, Decimal, Money};
    use std::collections::{BTreeSet, HashSet};

    #[test]
    fn validates_gregorian_dates() {
        let leap_day: Date = "2024-02-29".parse().unwrap();
        assert_eq!(leap_day, Date::new(2024, 2, 29).unwrap());
        assert_eq!(leap_day.components(), (2024, 2, 29));
        assert_eq!(leap_day.to_string(), "2024-02-29");
        assert!(leap_day < Date::new(2024, 3, 1).unwrap());
        assert!(Date::new(2000, 2, 29).is_ok());

        for invalid in [
            "2023-02-29",
            "1900-02-29",
            "2025-04-31",
            "2025-00-01",
            "2025-13-01",
            "2025-01-00",
            "0000-00-00",
            "2025-1-01",
            "2025-01-０",
            "2025-+1-01",
            "2025-01-01 ",
        ] {
            assert_eq!(invalid.parse::<Date>(), Err(ProvenanceError::InvalidDate));
        }
        assert_eq!(Date::new(10_000, 1, 1), Err(ProvenanceError::InvalidDate));
    }

    #[test]
    fn compares_by_utc_and_retains_source_offset() {
        let trade_date = Date::new(2025, 1, 1).unwrap();
        let utc_date = Date::new(2024, 12, 31).unwrap();
        let local = Moment::new(trade_date, 0, 30, 0, 0, 180).unwrap();
        let utc = Moment::new(utc_date, 21, 30, 0, 0, 0).unwrap();
        assert_eq!(local, utc);
        assert_eq!(local.unix_timestamp(), (1_735_680_600, 0));
        assert_eq!(local.offset_minutes(), 180);
        assert_eq!(utc.offset_minutes(), 0);
        assert_eq!(local.local_date(), trade_date);
        assert_eq!(utc.local_date(), utc_date);
        assert_eq!(local.local_time(), (0, 30, 0, 0));
        assert_eq!(BTreeSet::from([local, utc]).len(), 1);
        assert_eq!(HashSet::from([local, utc]).len(), 1);

        let next = Moment::new(utc_date, 21, 30, 0, 1, 0).unwrap();
        assert!(next > local);
        assert_eq!(next.unix_timestamp(), (1_735_680_600, 1));
    }

    #[test]
    fn converts_unix_timestamps_across_calendar_boundaries() {
        let samples = [
            (MIN_UNIX_SECONDS, (1, 1, 1), (0, 0, 0, 0)),
            (-1, (1969, 12, 31), (23, 59, 59, 0)),
            (0, (1970, 1, 1), (0, 0, 0, 0)),
            (951_782_400, (2000, 2, 29), (0, 0, 0, 0)),
            (1_709_164_800, (2024, 2, 29), (0, 0, 0, 0)),
            (MAX_UNIX_SECONDS, (9999, 12, 31), (23, 59, 59, 0)),
        ];
        for (unix_seconds, expected_date, expected_time) in samples {
            let moment = Moment::from_unix_timestamp(unix_seconds, 0).unwrap();
            assert_eq!(moment.local_date().components(), expected_date);
            assert_eq!(moment.local_time(), expected_time);
            let (hour, minute, second, nanos) = expected_time;
            let round_trip = Moment::new(moment.local_date(), hour, minute, second, nanos, 0);
            assert_eq!(round_trip, Ok(moment));
        }

        let west = Moment::new(
            Date::new(1969, 12, 31).unwrap(),
            18,
            59,
            59,
            500_000_000,
            -300,
        )
        .unwrap();
        let utc = Moment::from_unix_timestamp(-1, 500_000_000).unwrap();
        assert_eq!(west, utc);
        assert_eq!(west.local_time(), (18, 59, 59, 500_000_000));
        assert!(west < Moment::from_unix_timestamp(0, 0).unwrap());

        let year_end = Date::new(2024, 12, 31).unwrap();
        let west = Moment::new(year_end, 20, 30, 0, 0, -240).unwrap();
        let utc = Moment::from_unix_timestamp(west.unix_timestamp().0, 0).unwrap();
        assert_eq!(west.local_date(), year_end);
        assert_eq!(utc.local_date().components(), (2025, 1, 1));
        assert_eq!(utc.local_time(), (0, 30, 0, 0));
    }

    #[test]
    fn rejects_invalid_time_offset_and_overflow() {
        let date = Date::new(2025, 1, 1).unwrap();
        for (hour, minute, second, nanos) in [
            (24, 0, 0, 0),
            (0, 60, 0, 0),
            (0, 0, 60, 0),
            (0, 0, 0, 1_000_000_000),
        ] {
            assert_eq!(
                Moment::new(date, hour, minute, second, nanos, 0),
                Err(ProvenanceError::InvalidTime)
            );
        }
        for offset in [i16::MIN, -1440, 1440, i16::MAX] {
            assert_eq!(
                Moment::new(date, 0, 0, 0, 0, offset),
                Err(ProvenanceError::InvalidOffset)
            );
        }
        for offset in [-1439, 1439] {
            assert_eq!(
                Moment::new(date, 0, 0, 0, 999_999_999, offset)
                    .unwrap()
                    .offset_minutes(),
                offset
            );
        }
        for seconds in [
            i64::MIN,
            MIN_UNIX_SECONDS - 1,
            MAX_UNIX_SECONDS + 1,
            i64::MAX,
        ] {
            assert_eq!(
                Moment::from_unix_timestamp(seconds, 0),
                Err(ProvenanceError::MomentOutOfRange)
            );
        }
        assert_eq!(
            Moment::from_unix_timestamp(0, 1_000_000_000),
            Err(ProvenanceError::InvalidTime)
        );
        let first = Date::new(1, 1, 1).unwrap();
        let last = Date::new(9999, 12, 31).unwrap();
        assert_eq!(
            Moment::new(first, 0, 0, 0, 0, 1),
            Err(ProvenanceError::MomentOutOfRange)
        );
        assert_eq!(
            Moment::new(last, 23, 59, 59, 0, -1),
            Err(ProvenanceError::MomentOutOfRange)
        );
    }

    #[test]
    fn rejects_blank_sources_without_normalizing_ids() {
        for id in ["", " ", "\t\n", "\u{2003}"] {
            assert_eq!(SourceId::new(id), Err(ProvenanceError::EmptySourceId));
        }
        let source = SourceId::new(" DEMO ").unwrap();
        assert_eq!(source.as_str(), " DEMO ");
        assert_ne!(source, SourceId::new(" demo ").unwrap());
    }

    #[test]
    fn keeps_dates_times_and_value_states_separate() {
        let trade_date = Date::new(2025, 1, 1).unwrap();
        let event = Moment::new(trade_date, 0, 30, 0, 250_000_000, 180).unwrap();
        let published = Moment::new(trade_date, 0, 31, 0, 0, 180).unwrap();
        let received = Moment::new(trade_date, 0, 35, 0, 0, 180).unwrap();
        let mut provenance = Provenance {
            source: SourceId::new("demo-venue").unwrap(),
            source_reference: Some("example-001".to_owned()),
            trading_date: Some(trade_date),
            event_at: Some(event),
            received_at: received,
            published_at: Some(PublicationTime::Moment(published)),
        };
        assert_eq!(provenance.trading_date, Some(trade_date));
        assert_eq!(provenance.event_at, Some(event));
        assert_eq!(
            provenance.published_at,
            Some(PublicationTime::Moment(published))
        );
        assert_eq!(provenance.received_at, received);
        assert!(event < published && published < received);

        provenance.published_at = Some(PublicationTime::Date(trade_date));
        assert_ne!(
            provenance.published_at,
            Some(PublicationTime::Moment(published))
        );
        assert_ne!(provenance.published_at, None);

        let zero = Money {
            amount: Decimal::ZERO,
            currency: Currency::Rub,
        };
        assert_ne!(ObservationValue::Confirmed(zero), ObservationValue::Unknown);
        assert_ne!(
            ObservationValue::Confirmed(zero),
            ObservationValue::Scenario(zero)
        );
        assert_ne!(ObservationValue::Scenario(zero), ObservationValue::Unknown);
    }
}
