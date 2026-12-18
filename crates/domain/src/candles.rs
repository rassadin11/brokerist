//! Проверенная свеча OHLCV и полуоткрытые интервалы торгового календаря или UTC.

use std::{error::Error, fmt};

use crate::{
    instruments::{AssetKind, Catalog, TradingKey},
    provenance::{Date, Moment, Provenance, ProvenanceError, SourceId},
    values::{Currency, Decimal, Quantity, Unit, ValueError},
};

const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;
const WEEK: i64 = 7 * DAY;

/// Размер свечи. Неделя начинается в понедельник, месяц календарный.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Interval {
    Hour,
    FourHours,
    Day,
    Week,
    Month,
}

impl Interval {
    fn intraday_seconds(self) -> Option<i64> {
        match self {
            Self::Hour => Some(HOUR),
            Self::FourHours => Some(4 * HOUR),
            _ => None,
        }
    }
}

/// Вид отдельной сессии из календаря торгового режима.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionKind {
    Morning,
    Main,
    Evening,
    Weekend,
}

/// Состав сессий ряда. Значение независимо от идентификатора торгового режима.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionComposition {
    /// Круглосуточные криптопары, для которых фильтр сессий неприменим.
    Continuous,
    /// В ряд включены только сессии указанного вида.
    Only(SessionKind),
    /// В ряд включены все предусмотренные для режима сессии.
    All,
    /// Поставщик не подтверждает состав. Фильтр основной сессии неприменим.
    Unknown,
}

/// Одна сессия из внешнего календаря режима, включая её торговую дату.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TradingSession {
    trading_date: Date,
    kind: SessionKind,
    start: Moment,
    end: Moment,
}

impl TradingSession {
    /// Принимает торговую дату и границы [начало, конец) с точностью до наносекунд.
    /// Возвращает [CandleError::InvalidBounds], если конец не позже начала.
    /// Торговая дата может отличаться от местной даты начала.
    pub fn new(
        trading_date: Date,
        kind: SessionKind,
        start: Moment,
        end: Moment,
    ) -> Result<Self, CandleError> {
        if end <= start {
            return Err(CandleError::InvalidBounds);
        }
        Ok(Self {
            trading_date,
            kind,
            start,
            end,
        })
    }
}

/// Проверенный полуоткрытый интервал свечи с календарной привязкой.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CandlePeriod {
    interval: Interval,
    sessions: SessionComposition,
    start: Moment,
    end: Moment,
    trading_date: Option<Date>,
    session_kind: Option<SessionKind>,
}

impl CandlePeriod {
    /// Интервал круглосуточной пары, содержащий момент at на шкале UTC.
    ///
    /// Возвращает границы с нулевым смещением. Часы отсчитываются от 00:00 UTC,
    /// сутки начинаются в полночь, неделя в понедельник, месяц в первое число.
    /// Возвращает [CandleError::Time], если граница выходит за диапазон дат.
    pub fn utc(interval: Interval, at: Moment) -> Result<Self, CandleError> {
        let seconds = at.unix_timestamp().0;
        let (start, end) = match interval {
            Interval::Hour => utc_block(seconds, HOUR, 0)?,
            Interval::FourHours => utc_block(seconds, 4 * HOUR, 0)?,
            Interval::Day => utc_block(seconds, DAY, 0)?,
            Interval::Week => utc_block(seconds, WEEK, 3 * DAY)?,
            Interval::Month => {
                let (year, month, _) = utc_moment(seconds)?.local_date().components();
                let (next_year, next_month) = if month == 12 {
                    (year + 1, 1)
                } else {
                    (year, month + 1)
                };
                (
                    midnight(Date::new(year, month, 1)?)?,
                    midnight(Date::new(next_year, next_month, 1)?)?,
                )
            }
        };
        Ok(Self {
            interval,
            sessions: SessionComposition::Continuous,
            start,
            end,
            trading_date: None,
            session_kind: None,
        })
    }

    /// Интервал 1h или 4h внутри переданной сессии режима, содержащей at.
    ///
    /// Блок отсчитывается от открытия сессии. Последний блок заканчивается
    /// закрытием сессии и может быть короче. Внутренние границы возвращаются
    /// в UTC. Границы, совпадающие с открытием или закрытием, сохраняют смещение
    /// из календаря. Для [SessionComposition::Unknown] сессия задаёт только сетку.
    ///
    /// Отклоняет неподходящий интервал, неприменимый состав, исключённый вид
    /// сессии и момент за границами сессии, в том числе точно на её конце.
    pub fn exchange_intraday(
        interval: Interval,
        at: Moment,
        sessions: SessionComposition,
        session: TradingSession,
    ) -> Result<Self, CandleError> {
        let width = interval
            .intraday_seconds()
            .ok_or(CandleError::InvalidInterval)?;
        if !includes(sessions, session.kind)? || at < session.start || at >= session.end {
            return Err(CandleError::NoSession);
        }
        let (opening_seconds, opening_nanos) = session.start.unix_timestamp();
        let (at_seconds, at_nanos) = at.unix_timestamp();
        let elapsed = at_seconds - opening_seconds - i64::from(at_nanos < opening_nanos);
        let start_seconds = opening_seconds + elapsed.div_euclid(width) * width;
        let start = if start_seconds == opening_seconds {
            session.start
        } else {
            Moment::from_unix_timestamp(start_seconds, opening_nanos)?
        };
        let next = (start_seconds + width, opening_nanos);
        let end = if next >= session.end.unix_timestamp() {
            session.end
        } else {
            Moment::from_unix_timestamp(next.0, next.1)?
        };
        Ok(Self {
            interval,
            sessions,
            start,
            end,
            trading_date: Some(session.trading_date),
            session_kind: Some(session.kind),
        })
    }

    /// Границы 1d, 1w или 1M по переданному календарю одного торгового режима.
    ///
    /// date выбирает календарный день, неделю с понедельника или месяц по
    /// торговым датам. Начало берётся из первой подходящей сессии, конец из
    /// последней. Перерывы внутри окна сохраняются в календаре вызывающей стороны.
    /// Для [SessionComposition::Unknown] переданный календарь задаёт сетку,
    /// а состав OHLCV остаётся неизвестным.
    ///
    /// Подавай полный календарь нужного периода в порядке открытия сессий.
    /// Отклоняются внутридневный интервал, круглосуточный состав, календарь
    /// с пересечениями или обратным порядком торговых дат и отсутствие сессии
    /// для выбранного периода и состава. Полноту календаря проверяет вызывающий код.
    pub fn exchange_calendar(
        interval: Interval,
        date: Date,
        sessions: SessionComposition,
        calendar: &[TradingSession],
    ) -> Result<Self, CandleError> {
        if interval.intraday_seconds().is_some() {
            return Err(CandleError::InvalidInterval);
        }
        if sessions == SessionComposition::Continuous {
            return Err(CandleError::InvalidSessions);
        }
        let period = calendar_group(interval, date)?;
        let mut previous: Option<&TradingSession> = None;
        let mut first = None;
        let mut last = None;
        for session in calendar {
            if previous.is_some_and(|item| {
                item.end > session.start || item.trading_date > session.trading_date
            }) {
                return Err(CandleError::InvalidCalendar);
            }
            previous = Some(session);
            if includes(sessions, session.kind)?
                && calendar_group(interval, session.trading_date)? == period
            {
                first.get_or_insert(session.start);
                last = Some(session.end);
            }
        }
        Ok(Self {
            interval,
            sessions,
            start: first.ok_or(CandleError::NoSession)?,
            end: last.ok_or(CandleError::NoSession)?,
            trading_date: (interval == Interval::Day).then_some(date),
            session_kind: None,
        })
    }

    /// Размер интервала.
    pub fn interval(self) -> Interval {
        self.interval
    }

    /// Состав сессий данных, заявленный вызывающим кодом.
    pub fn sessions(self) -> SessionComposition {
        self.sessions
    }

    /// Включённое начало. Сравнение моментов идёт на шкале UTC.
    pub fn start(self) -> Moment {
        self.start
    }

    /// Исключённый конец. Сравнение моментов идёт на шкале UTC.
    pub fn end(self) -> Moment {
        self.end
    }

    /// Торговая дата внутридневной или дневной свечи РФ по календарю.
    pub fn trading_date(self) -> Option<Date> {
        self.trading_date
    }

    /// Вид календарной сессии для 1h и 4h РФ. Для неизвестного состава
    /// описывает сетку и не подтверждает, какие сделки вошли в данные.
    pub fn session_kind(self) -> Option<SessionKind> {
        self.session_kind
    }
}

fn includes(sessions: SessionComposition, kind: SessionKind) -> Result<bool, CandleError> {
    match sessions {
        SessionComposition::Continuous => Err(CandleError::InvalidSessions),
        SessionComposition::Only(selected) => Ok(selected == kind),
        SessionComposition::All | SessionComposition::Unknown => Ok(true),
    }
}

fn utc_moment(seconds: i64) -> Result<Moment, ProvenanceError> {
    Moment::from_unix_timestamp(seconds, 0)
}

fn midnight(date: Date) -> Result<Moment, ProvenanceError> {
    Moment::new(date, 0, 0, 0, 0, 0)
}

fn utc_block(seconds: i64, width: i64, shift: i64) -> Result<(Moment, Moment), ProvenanceError> {
    let start = seconds - (seconds + shift).rem_euclid(width);
    Ok((utc_moment(start)?, utc_moment(start + width)?))
}

fn calendar_group(interval: Interval, date: Date) -> Result<i64, CandleError> {
    match interval {
        Interval::Day => Ok(midnight(date)?.unix_timestamp().0.div_euclid(DAY)),
        Interval::Week => Ok((midnight(date)?.unix_timestamp().0 + 3 * DAY).div_euclid(WEEK)),
        Interval::Month => {
            let (year, month, _) = date.components();
            Ok(i64::from(year) * 12 + i64::from(month))
        }
        _ => Err(CandleError::InvalidInterval),
    }
}

/// Единица всех четырёх цен свечи.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PriceUnit {
    /// Сумма в заданной валюте за одну единицу базового объёма.
    CurrencyPerUnit(Currency),
    /// Проценты текущего номинала облигации. 97.25 означает 97,25 %.
    NominalPercent,
}

/// Состояние корректировок поставщика.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Adjustment {
    /// Цена прошедших торгов на исходной шкале.
    AsTraded,
    /// Идентификатор метода и, если применимо, его базы или версии.
    Adjusted { method: String },
    /// Состояние корректировки не подтверждено.
    Unknown,
}

/// Метаданные совместимости свечей одного ряда. Источник, торговый режим
/// и состав сессий сравниваются независимо. Строки сравниваются точно.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CandleKey {
    pub trading: TradingKey,
    pub source: SourceId,
    pub interval: Interval,
    pub sessions: SessionComposition,
    pub price_unit: PriceUnit,
    pub volume_unit: Unit,
    pub adjustment: Adjustment,
}

/// Точные цены в общей единице [CandleKey::price_unit]. Порядок полей — OHLC.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ohlc {
    pub open: Decimal,
    pub high: Decimal,
    pub low: Decimal,
    pub close: Decimal,
}

/// Завершённость наблюдения по данным источника или явно заданному правилу адаптера.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CandleStatus {
    Open,
    Closed,
    Unknown,
}

/// Происхождение и исходные метки времени со смещением поставщика.
/// Метка правой границы может быть включительной или отличаться от календаря.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CandleObservation {
    pub provenance: Provenance,
    pub source_start: Option<Moment>,
    pub source_end: Option<Moment>,
}

/// Одна проверенная свеча. Объём и OHLC сохранены без округления или агрегации.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Candle {
    key: CandleKey,
    period: CandlePeriod,
    prices: Ohlc,
    volume: Quantity,
    status: CandleStatus,
    observation: CandleObservation,
}

impl Candle {
    /// Создаёт свечу из проверенного периода, точных цен и базового объёма.
    ///
    /// Штуки ценных бумаг целые, BTC и ETH допускают дроби, ноль допустим.
    /// Цены неотрицательны, минимум и максимум охватывают открытие и закрытие.
    /// Криптопары используют круглосуточную сетку и цену в USDT за BTC или ETH.
    /// Каталог задаёт инструмент, единицу объёма и валюту торгового режима.
    /// Процент текущего номинала допустим для облигации.
    /// Период, исходные метки и завершённость сохраняются раздельно.
    ///
    /// Возвращает ошибку, если режим отсутствует в каталоге, метаданные или период
    /// несовместимы, источники различаются, исходные границы идут в обратном порядке
    /// либо торговая дата противоречит календарю. Отклоняет пустой метод корректировки,
    /// отрицательную цену, ошибочный порядок OHLC и недопустимый объём.
    pub fn new(
        catalog: &Catalog,
        key: CandleKey,
        period: CandlePeriod,
        prices: Ohlc,
        volume: Decimal,
        status: CandleStatus,
        observation: CandleObservation,
    ) -> Result<Self, CandleError> {
        if key.interval != period.interval || key.sessions != period.sessions {
            return Err(CandleError::PeriodMismatch);
        }
        if key.source != observation.provenance.source {
            return Err(CandleError::SourceMismatch);
        }
        if let (Some(start), Some(end)) = (observation.source_start, observation.source_end) {
            if end < start {
                return Err(CandleError::InvalidBounds);
            }
        }
        if let (Some(expected), Some(actual)) =
            (period.trading_date, observation.provenance.trading_date)
        {
            if expected != actual {
                return Err(CandleError::TradingDateMismatch);
            }
        }
        let trading_mode = catalog
            .trading_mode(&key.trading)
            .ok_or(CandleError::UnknownTradingMode)?;
        let instrument = catalog
            .instrument(&key.trading.instrument)
            .ok_or(CandleError::UnknownTradingMode)?;
        let valid_price = match key.price_unit {
            PriceUnit::CurrencyPerUnit(currency) => currency == trading_mode.currency,
            PriceUnit::NominalPercent => instrument.kind == AssetKind::Bond,
        };
        if key.volume_unit != instrument.kind.unit() || !valid_price {
            return Err(CandleError::InvalidUnits);
        }
        let continuous = key.sessions == SessionComposition::Continuous;
        if continuous != matches!(instrument.kind, AssetKind::CryptoPair(_)) {
            return Err(CandleError::InvalidSessions);
        }
        if matches!(&key.adjustment, Adjustment::Adjusted { method } if method.trim().is_empty()) {
            return Err(CandleError::EmptyAdjustmentMethod);
        }
        if [prices.open, prices.high, prices.low, prices.close]
            .into_iter()
            .any(|price| price < Decimal::ZERO)
        {
            return Err(CandleError::NegativePrice);
        }
        if prices.low > prices.open.min(prices.close) || prices.high < prices.open.max(prices.close)
        {
            return Err(CandleError::InvalidOhlc);
        }
        let volume = Quantity::new(volume, key.volume_unit).map_err(CandleError::Volume)?;
        Ok(Self {
            key,
            period,
            prices,
            volume,
            status,
            observation,
        })
    }

    /// Метаданные, общие для совместимых свечей ряда.
    pub fn key(&self) -> &CandleKey {
        &self.key
    }

    /// Календарный полуоткрытый интервал.
    pub fn period(&self) -> CandlePeriod {
        self.period
    }

    /// Точные OHLC в единице из ключа.
    pub fn prices(&self) -> Ohlc {
        self.prices
    }

    /// Точный базовый объём с единицей.
    pub fn volume(&self) -> Quantity {
        self.volume
    }

    /// Статус завершённости на момент наблюдения.
    pub fn status(&self) -> CandleStatus {
        self.status
    }

    /// Источник, метки события, получения и исходные границы.
    pub fn observation(&self) -> &CandleObservation {
        &self.observation
    }
}

/// Нарушение контракта периода, метаданных или значений свечи.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CandleError {
    InvalidBounds,
    InvalidInterval,
    InvalidSessions,
    InvalidCalendar,
    NoSession,
    Time(ProvenanceError),
    PeriodMismatch,
    SourceMismatch,
    TradingDateMismatch,
    UnknownTradingMode,
    InvalidUnits,
    EmptyAdjustmentMethod,
    NegativePrice,
    InvalidOhlc,
    Volume(ValueError),
}

impl From<ProvenanceError> for CandleError {
    fn from(error: ProvenanceError) -> Self {
        Self::Time(error)
    }
}

impl fmt::Display for CandleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidBounds => "конец интервала должен быть позже начала",
            Self::InvalidInterval => "интервал не поддерживается этим способом построения",
            Self::InvalidSessions => "состав сессий несовместим с календарём или инструментом",
            Self::InvalidCalendar => "сессии пересекаются или нарушают порядок календаря",
            Self::NoSession => "для заданных условий нет подходящей сессии",
            Self::Time(error) => return write!(f, "граница свечи: {error}"),
            Self::PeriodMismatch => "период не соответствует интервалу или составу сессий",
            Self::SourceMismatch => "источник наблюдения не соответствует ключу",
            Self::TradingDateMismatch => "торговая дата наблюдения не соответствует календарю",
            Self::UnknownTradingMode => "инструмент и торговый режим отсутствуют в каталоге",
            Self::InvalidUnits => "единицы цены или объёма не совпадают с каталогом",
            Self::EmptyAdjustmentMethod => "у корректировки отсутствует метод",
            Self::NegativePrice => "цена отрицательна",
            Self::InvalidOhlc => "открытие и закрытие должны лежать между минимумом и максимумом",
            Self::Volume(error) => return write!(f, "объём свечи: {error}"),
        };
        f.write_str(message)
    }
}

impl Error for CandleError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Time(error) => Some(error),
            Self::Volume(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        instruments::{
            CryptoAsset, Instrument, InstrumentId, IssuerLink, TradingMode, TradingModeId,
        },
        values::LotSize,
    };

    fn time(day: &str, hour: u8, minute: u8, offset: i16) -> Moment {
        Moment::new(day.parse().unwrap(), hour, minute, 0, 0, offset).unwrap()
    }

    fn session(day: &str, kind: SessionKind, start: (u8, u8), end: (u8, u8)) -> TradingSession {
        TradingSession::new(
            day.parse().unwrap(),
            kind,
            time(day, start.0, start.1, 180),
            time(day, end.0, end.1, 180),
        )
        .unwrap()
    }

    fn bounds(period: CandlePeriod) -> (Moment, Moment) {
        (period.start(), period.end())
    }

    fn key(period: CandlePeriod, instrument: &str, unit: Unit, price: PriceUnit) -> CandleKey {
        CandleKey {
            trading: TradingKey {
                instrument: InstrumentId::new(instrument).unwrap(),
                mode: TradingModeId::new("demo-venue/board").unwrap(),
            },
            source: SourceId::new("demo-source").unwrap(),
            interval: period.interval(),
            sessions: period.sessions(),
            price_unit: price,
            volume_unit: unit,
            adjustment: Adjustment::AsTraded,
        }
    }

    fn catalog(key: &CandleKey, kind: AssetKind, currency: Currency) -> Catalog {
        let mut catalog = Catalog::default();
        catalog
            .insert_instrument(Instrument {
                id: key.trading.instrument.clone(),
                kind,
                issuer: IssuerLink::Unknown,
            })
            .unwrap();
        catalog
            .insert_trading_mode(TradingMode {
                key: key.trading.clone(),
                ticker: key.trading.instrument.as_str().to_owned(),
                currency,
                lot_size: (kind.unit() == Unit::Security).then(|| LotSize::new(1).unwrap()),
            })
            .unwrap();
        catalog
    }

    fn observation(key: &CandleKey, period: CandlePeriod) -> CandleObservation {
        CandleObservation {
            provenance: Provenance {
                source: key.source.clone(),
                source_reference: Some("example".to_owned()),
                trading_date: period.trading_date(),
                event_at: None,
                published_at: None,
                received_at: period.end(),
            },
            source_start: Some(period.start()),
            source_end: None,
        }
    }

    fn prices() -> Ohlc {
        Ohlc {
            open: "97.25".parse().unwrap(),
            high: "99".parse().unwrap(),
            low: "96".parse().unwrap(),
            close: "98".parse().unwrap(),
        }
    }

    #[test]
    fn aligns_all_five_utc_intervals_on_leap_day() {
        let local = time("2024-02-29", 22, 57, 180);
        for (interval, start_day, start_hour, end_day, end_hour) in [
            (Interval::Hour, "2024-02-29", 19, "2024-02-29", 20),
            (Interval::FourHours, "2024-02-29", 16, "2024-02-29", 20),
            (Interval::Day, "2024-02-29", 0, "2024-03-01", 0),
            (Interval::Week, "2024-02-26", 0, "2024-03-04", 0),
            (Interval::Month, "2024-02-01", 0, "2024-03-01", 0),
        ] {
            let period = CandlePeriod::utc(interval, local).unwrap();
            assert_eq!(
                bounds(period),
                (
                    time(start_day, start_hour, 0, 0),
                    time(end_day, end_hour, 0, 0)
                )
            );
            assert_eq!(period.start().offset_minutes(), 0);
            assert_eq!(period.end().offset_minutes(), 0);
            assert_eq!(period.sessions(), SessionComposition::Continuous);
        }
    }

    #[test]
    fn utc_week_starts_on_monday_and_handles_pre_epoch_dates() {
        let monday = time("1969-12-29", 0, 0, 0);
        let sunday = time("1969-12-28", 23, 59, 0);
        assert_eq!(
            CandlePeriod::utc(Interval::Week, monday).unwrap().start(),
            monday
        );
        assert_eq!(
            CandlePeriod::utc(Interval::Week, sunday).unwrap().end(),
            monday
        );
        assert!(matches!(
            CandlePeriod::utc(Interval::Month, time("9999-12-31", 1, 0, 0)),
            Err(CandleError::Time(_))
        ));
    }

    #[test]
    fn aligns_exchange_blocks_to_session_open_and_clips_last_block() {
        let day = "2024-02-29";
        let main = session(day, SessionKind::Main, (10, 15), (16, 45));
        let only = SessionComposition::Only(SessionKind::Main);
        let since_noon = time(day, 12, 0, 180);
        let first =
            CandlePeriod::exchange_intraday(Interval::FourHours, since_noon, only, main).unwrap();
        assert_eq!(
            bounds(first),
            (time(day, 10, 15, 180), time(day, 14, 15, 180))
        );
        assert_eq!(first.start().offset_minutes(), 180);
        assert_eq!(first.session_kind(), Some(SessionKind::Main));

        let last =
            CandlePeriod::exchange_intraday(Interval::FourHours, first.end(), only, main).unwrap();
        assert_eq!(
            bounds(last),
            (time(day, 14, 15, 180), time(day, 16, 45, 180))
        );
        assert_eq!(last.end().offset_minutes(), 180);
        let hour = CandlePeriod::exchange_intraday(Interval::Hour, since_noon, only, main).unwrap();
        assert_eq!(
            bounds(hour),
            (time(day, 11, 15, 180), time(day, 12, 15, 180))
        );
        assert_eq!(
            CandlePeriod::exchange_intraday(Interval::Hour, last.end(), only, main),
            Err(CandleError::NoSession)
        );
        assert_eq!(
            CandlePeriod::exchange_intraday(Interval::Day, since_noon, only, main),
            Err(CandleError::InvalidInterval)
        );
    }

    #[test]
    fn distinguishes_main_morning_evening_weekend_all_and_unknown() {
        let day = "2024-02-29";
        let weekend = "2024-03-02";
        let calendar = [
            session(day, SessionKind::Morning, (7, 0), (9, 0)),
            session(day, SessionKind::Main, (10, 15), (16, 45)),
            session(day, SessionKind::Evening, (19, 0), (23, 0)),
            session(weekend, SessionKind::Weekend, (10, 0), (16, 0)),
        ];
        for item in calendar {
            let only = SessionComposition::Only(item.kind);
            let period =
                CandlePeriod::exchange_calendar(Interval::Day, item.trading_date, only, &calendar)
                    .unwrap();
            assert_eq!(bounds(period), (item.start, item.end));
            assert_eq!(period.sessions(), only);
        }

        let date = day.parse().unwrap();
        let all = CandlePeriod::exchange_calendar(
            Interval::Day,
            date,
            SessionComposition::All,
            &calendar,
        )
        .unwrap();
        let unknown = CandlePeriod::exchange_calendar(
            Interval::Day,
            date,
            SessionComposition::Unknown,
            &calendar,
        )
        .unwrap();
        assert_eq!(bounds(all), (calendar[0].start, calendar[2].end));
        assert_eq!(bounds(unknown), bounds(all));
        assert_ne!(all, unknown);
        assert_eq!(unknown.sessions(), SessionComposition::Unknown);
        assert_eq!(
            CandlePeriod::exchange_calendar(
                Interval::Day,
                date,
                SessionComposition::Only(SessionKind::Weekend),
                &calendar
            ),
            Err(CandleError::NoSession)
        );
        assert_eq!(
            CandlePeriod::exchange_calendar(
                Interval::Day,
                date,
                SessionComposition::Continuous,
                &calendar
            ),
            Err(CandleError::InvalidSessions)
        );
    }

    #[test]
    fn groups_exchange_weeks_and_months_by_trading_date() {
        let overnight = TradingSession::new(
            "2024-02-26".parse().unwrap(),
            SessionKind::Morning,
            time("2024-02-25", 23, 0, 180),
            time("2024-02-26", 7, 0, 180),
        )
        .unwrap();
        let calendar = [
            session("2024-02-01", SessionKind::Main, (10, 0), (16, 0)),
            session("2024-02-25", SessionKind::Weekend, (10, 0), (16, 0)),
            overnight,
            session("2024-02-29", SessionKind::Main, (10, 0), (16, 0)),
            session("2024-03-02", SessionKind::Weekend, (10, 0), (16, 0)),
            session("2024-03-04", SessionKind::Main, (10, 0), (16, 0)),
        ];
        let day = "2024-02-29".parse().unwrap();
        let week = CandlePeriod::exchange_calendar(
            Interval::Week,
            day,
            SessionComposition::All,
            &calendar,
        )
        .unwrap();
        let month = CandlePeriod::exchange_calendar(
            Interval::Month,
            day,
            SessionComposition::All,
            &calendar,
        )
        .unwrap();
        assert_eq!(bounds(week), (overnight.start, calendar[4].end));
        assert_eq!(bounds(month), (calendar[0].start, calendar[3].end));
        assert_eq!(month.trading_date(), None);
    }

    #[test]
    fn rejects_reversed_bounds_and_ambiguous_exchange_calendars() {
        let day = "2024-02-29";
        let morning = session(day, SessionKind::Morning, (7, 0), (10, 0));
        let event = morning.start;
        assert_eq!(
            TradingSession::new(event.local_date(), SessionKind::Main, morning.end, event),
            Err(CandleError::InvalidBounds)
        );
        let main = session(day, SessionKind::Main, (9, 0), (16, 0));
        let evening = session(day, SessionKind::Evening, (19, 0), (23, 0));
        for calendar in [[morning, main], [evening, morning]] {
            assert_eq!(
                CandlePeriod::exchange_calendar(
                    Interval::Day,
                    event.local_date(),
                    SessionComposition::All,
                    &calendar
                ),
                Err(CandleError::InvalidCalendar)
            );
        }
    }

    #[test]
    fn accepts_bond_nominal_percent_and_confirmed_zero_volume() {
        let day = "2024-02-29";
        let main = session(day, SessionKind::Main, (10, 15), (16, 45));
        let period = CandlePeriod::exchange_intraday(
            Interval::Hour,
            main.start,
            SessionComposition::Only(SessionKind::Main),
            main,
        )
        .unwrap();
        let key = key(period, "B1", Unit::Security, PriceUnit::NominalPercent);
        let obs = observation(&key, period);
        let catalog = catalog(&key, AssetKind::Bond, Currency::Rub);
        let candle = Candle::new(
            &catalog,
            key,
            period,
            prices(),
            Decimal::ZERO,
            CandleStatus::Closed,
            obs,
        )
        .unwrap();
        assert_eq!(candle.prices().open, "97.25".parse().unwrap());
        assert_eq!(candle.key().price_unit, PriceUnit::NominalPercent);
        assert_eq!(candle.volume().amount(), Decimal::ZERO);
        assert_eq!(candle.volume().unit(), Unit::Security);
        assert_eq!(candle.status(), CandleStatus::Closed);
    }

    #[test]
    fn keeps_crypto_base_units_and_early_source_end_with_original_times() {
        let day = "2024-02-29";
        let original_start = time(day, 15, 0, 180);
        let original_end = time(day, 18, 30, 180);
        let period = CandlePeriod::utc(Interval::FourHours, original_start).unwrap();
        for (instrument, asset) in [("ETHUSDT", CryptoAsset::Eth), ("BTCUSDT", CryptoAsset::Btc)] {
            let kind = AssetKind::CryptoPair(asset);
            let unit = kind.unit();
            let key = key(
                period,
                instrument,
                unit,
                PriceUnit::CurrencyPerUnit(Currency::Usdt),
            );
            let mut obs = observation(&key, period);
            obs.source_start = Some(original_start);
            obs.source_end = Some(original_end);
            obs.provenance.event_at = Some(original_end);
            let amount = "0.40000001".parse().unwrap();
            let catalog = catalog(&key, kind, Currency::Usdt);
            let candle = Candle::new(
                &catalog,
                key,
                period,
                prices(),
                amount,
                CandleStatus::Open,
                obs,
            )
            .unwrap();
            assert_eq!(candle.volume().amount(), amount);
            assert_eq!(candle.volume().unit(), unit);
            assert_eq!(
                candle.observation().source_start.unwrap().offset_minutes(),
                180
            );
            assert_eq!(candle.observation().source_end, Some(original_end));
            assert_eq!(candle.observation().provenance.event_at, Some(original_end));
            assert!(original_end < candle.period().end());
            assert_eq!(candle.period().end(), time(day, 16, 0, 0));
            assert_eq!(candle.status(), CandleStatus::Open);
        }
    }

    #[test]
    fn rejects_invalid_ohlc_negative_volume_and_incompatible_metadata() {
        let at = time("2024-02-29", 12, 0, 0);
        let period = CandlePeriod::utc(Interval::Hour, at).unwrap();
        let good = key(
            period,
            "ETHUSDT",
            Unit::Eth,
            PriceUnit::CurrencyPerUnit(Currency::Usdt),
        );
        let catalog = catalog(
            &good,
            AssetKind::CryptoPair(CryptoAsset::Eth),
            Currency::Usdt,
        );
        let obs = observation(&good, period);
        let build = |key, prices, volume| {
            Candle::new(
                &catalog,
                key,
                period,
                prices,
                volume,
                CandleStatus::Unknown,
                obs.clone(),
            )
        };
        let above_high = Ohlc {
            close: "100".parse().unwrap(),
            ..prices()
        };
        let below_low = Ohlc {
            low: "97.50".parse().unwrap(),
            ..prices()
        };
        let negative = Ohlc {
            low: "-1".parse().unwrap(),
            ..prices()
        };
        for bad in [above_high, below_low] {
            assert_eq!(
                build(good.clone(), bad, Decimal::ZERO),
                Err(CandleError::InvalidOhlc)
            );
        }
        assert_eq!(
            build(good.clone(), negative, Decimal::ZERO),
            Err(CandleError::NegativePrice)
        );
        assert_eq!(
            build(good.clone(), prices(), "-1".parse().unwrap()),
            Err(CandleError::Volume(ValueError::NegativeValue))
        );

        for (bad_key, reason) in [
            (
                CandleKey {
                    interval: Interval::Day,
                    ..good.clone()
                },
                CandleError::PeriodMismatch,
            ),
            (
                CandleKey {
                    sessions: SessionComposition::All,
                    ..good.clone()
                },
                CandleError::PeriodMismatch,
            ),
            (
                CandleKey {
                    volume_unit: Unit::Btc,
                    ..good.clone()
                },
                CandleError::InvalidUnits,
            ),
            (
                CandleKey {
                    price_unit: PriceUnit::NominalPercent,
                    ..good.clone()
                },
                CandleError::InvalidUnits,
            ),
            (
                CandleKey {
                    price_unit: PriceUnit::CurrencyPerUnit(Currency::Usd),
                    ..good.clone()
                },
                CandleError::InvalidUnits,
            ),
            (
                CandleKey {
                    source: SourceId::new("other").unwrap(),
                    ..good.clone()
                },
                CandleError::SourceMismatch,
            ),
            (
                CandleKey {
                    adjustment: Adjustment::Adjusted {
                        method: "  ".to_owned(),
                    },
                    ..good
                },
                CandleError::EmptyAdjustmentMethod,
            ),
        ] {
            assert_eq!(build(bad_key, prices(), Decimal::ZERO), Err(reason));
        }
    }

    #[test]
    fn rejects_reversed_source_times_and_contradictory_trading_date() {
        let main = session("2024-02-29", SessionKind::Main, (10, 15), (16, 45));
        let period = CandlePeriod::exchange_intraday(
            Interval::Hour,
            main.start,
            SessionComposition::All,
            main,
        )
        .unwrap();
        let key = key(
            period,
            "A1",
            Unit::Security,
            PriceUnit::CurrencyPerUnit(Currency::Rub),
        );
        let catalog = catalog(&key, AssetKind::Share, Currency::Rub);
        let mut obs = observation(&key, period);
        obs.source_end = Some(time("2024-02-29", 10, 14, 180));
        assert_eq!(
            Candle::new(
                &catalog,
                key.clone(),
                period,
                prices(),
                Decimal::ZERO,
                CandleStatus::Closed,
                obs
            ),
            Err(CandleError::InvalidBounds)
        );
        let mut obs = observation(&key, period);
        obs.provenance.trading_date = Some("2024-02-28".parse().unwrap());
        assert_eq!(
            Candle::new(
                &catalog,
                key,
                period,
                prices(),
                Decimal::ZERO,
                CandleStatus::Closed,
                obs
            ),
            Err(CandleError::TradingDateMismatch)
        );
    }

    #[test]
    fn rejects_prices_and_modes_inconsistent_with_share_catalog() {
        let main = session("2024-02-29", SessionKind::Main, (10, 15), (16, 45));
        let period = CandlePeriod::exchange_intraday(
            Interval::Hour,
            main.start,
            SessionComposition::All,
            main,
        )
        .unwrap();
        let good = key(
            period,
            "A1",
            Unit::Security,
            PriceUnit::CurrencyPerUnit(Currency::Rub),
        );
        let catalog = catalog(&good, AssetKind::Share, Currency::Rub);
        let obs = observation(&good, period);
        for price_unit in [
            PriceUnit::NominalPercent,
            PriceUnit::CurrencyPerUnit(Currency::Cny),
        ] {
            let key = CandleKey {
                price_unit,
                ..good.clone()
            };
            assert_eq!(
                Candle::new(
                    &catalog,
                    key,
                    period,
                    prices(),
                    Decimal::ZERO,
                    CandleStatus::Closed,
                    obs.clone()
                ),
                Err(CandleError::InvalidUnits)
            );
        }
        assert_eq!(
            Candle::new(
                &Catalog::default(),
                good,
                period,
                prices(),
                Decimal::ZERO,
                CandleStatus::Closed,
                obs
            ),
            Err(CandleError::UnknownTradingMode)
        );
    }
}
