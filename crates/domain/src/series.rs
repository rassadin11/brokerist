//! Упорядоченная история свечей одного торгового режима и источника.

use std::{cmp::Ordering, error::Error, fmt};

use crate::candles::{Candle, CandleKey, CandleStatus, Interval, SessionComposition};

/// Свечи с одним ключом в порядке открытия по UTC с точностью до наносекунд.
/// Цены, объёмы, статусы и происхождение сохраняются в представлении свечи.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CandleSeries {
    key: CandleKey,
    candles: Vec<Candle>,
}

impl CandleSeries {
    /// Принимает исходный ряд в строго возрастающем порядке открытия.
    ///
    /// Пустой ряд допустим: ключ задаёт ожидаемые метаданные будущей свечи.
    /// Пропуски сохраняются. Несовместимый ключ, повтор начала, обратный
    /// порядок или пересечение периодов возвращают [SeriesError].
    pub fn new(key: CandleKey, candles: Vec<Candle>) -> Result<Self, SeriesError> {
        for (index, candle) in candles.iter().enumerate() {
            if candle.key() != &key {
                return Err(SeriesError::KeyMismatch);
            }
            if index > 0 {
                validate_next(&candles[index - 1], candle)?;
            }
        }
        Ok(Self { key, candles })
    }

    /// Общий ключ ряда, включая точные единицы цены и базового объёма.
    pub fn key(&self) -> &CandleKey {
        &self.key
    }

    /// Все исходные свечи в порядке открытия, включая неполные.
    pub fn candles(&self) -> &[Candle] {
        &self.candles
    }

    /// Выбирает свечи указанного состава сессий в исходном порядке.
    ///
    /// Совпадающий состав возвращает весь ряд. Из ряда всех сессий для 1h
    /// и 4h можно выбрать окна одного вида по календарной привязке T009.
    /// Для остальных преобразований возвращает [SeriesError::SessionsUnavailable],
    /// например при запросе основной сессии из дневных свечей всех сессий.
    pub fn for_sessions(
        &self,
        sessions: SessionComposition,
    ) -> Result<impl Iterator<Item = &Candle> + '_, SeriesError> {
        let session = match sessions {
            requested if requested == self.key.sessions => None,
            SessionComposition::Only(kind)
                if self.key.sessions == SessionComposition::All
                    && matches!(self.key.interval, Interval::Hour | Interval::FourHours) =>
            {
                Some(kind)
            }
            _ => return Err(SeriesError::SessionsUnavailable),
        };
        Ok(self
            .candles
            .iter()
            .filter(move |candle| session.is_none() || candle.period().session_kind() == session))
    }

    /// Добавляет более позднюю свечу или заменяет последнюю открытую свечу.
    ///
    /// Замена использует тот же календарный период и входящую свечу целиком,
    /// включая точные OHLC, общий объём периода и происхождение.
    /// Повтор периода, OHLCV и статуса сохраняет уже записанное наблюдение.
    /// Ошибка оставляет ряд в исходном состоянии. Ряд отклоняет несовместимые
    /// метаданные, пересечения, вставки в историю и изменения закрытых свечей.
    /// Изменение последней точки с неизвестным статусом или на неизвестный
    /// статус требует предварительного подтверждения вызывающим кодом.
    pub fn update(&mut self, candle: Candle) -> Result<SeriesUpdate, SeriesError> {
        if candle.key() != &self.key {
            return Err(SeriesError::KeyMismatch);
        }
        let Some(last) = self.candles.last_mut() else {
            self.candles.push(candle);
            return Ok(SeriesUpdate::Appended);
        };
        let start = candle.period().start();
        match start.cmp(&last.period().start()) {
            Ordering::Greater => {
                validate_next(last, &candle)?;
                self.candles.push(candle);
                Ok(SeriesUpdate::Appended)
            }
            Ordering::Equal => {
                if same_snapshot(last, &candle)? {
                    return Ok(SeriesUpdate::Unchanged);
                }
                if last.period() != candle.period() {
                    return Err(SeriesError::PeriodConflict);
                }
                if last.status() == CandleStatus::Unknown
                    || candle.status() == CandleStatus::Unknown
                {
                    return Err(SeriesError::UnconfirmedStatus);
                }
                *last = candle;
                Ok(SeriesUpdate::Replaced)
            }
            Ordering::Less => {
                let index = self
                    .candles
                    .binary_search_by_key(&start, |stored| stored.period().start())
                    .map_err(|_| SeriesError::OutOfOrder)?;
                if same_snapshot(&self.candles[index], &candle)? {
                    return Ok(SeriesUpdate::Unchanged);
                }
                Err(SeriesError::OutOfOrder)
            }
        }
    }
}

fn validate_next(previous: &Candle, next: &Candle) -> Result<(), SeriesError> {
    let previous = previous.period();
    let start = next.period().start();
    match start.cmp(&previous.start()) {
        Ordering::Less => Err(SeriesError::OutOfOrder),
        Ordering::Equal => Err(SeriesError::DuplicateStart),
        Ordering::Greater if start < previous.end() => Err(SeriesError::OverlappingPeriods),
        Ordering::Greater => Ok(()),
    }
}

fn same_snapshot(stored: &Candle, incoming: &Candle) -> Result<bool, SeriesError> {
    let same_data = stored.period() == incoming.period()
        && stored.prices() == incoming.prices()
        && stored.volume() == incoming.volume()
        && stored.status() == incoming.status();
    if !same_data && stored.status() == CandleStatus::Closed {
        return Err(SeriesError::ClosedConflict);
    }
    Ok(same_data)
}

/// Результат применения одного проверенного наблюдения.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SeriesUpdate {
    /// В конец добавлена свеча.
    Appended,
    /// Снимок последней открытой свечи заменён входящим.
    Replaced,
    /// Такой период, OHLCV и статус уже сохранены.
    Unchanged,
}

/// Нарушение порядка, совместимости или правил обновления ряда.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SeriesError {
    /// Полный ключ входящей свечи отличается от ключа ряда.
    KeyMismatch,
    /// Две исходные свечи имеют одинаковое начало.
    DuplicateStart,
    /// Нарушен порядок исходного ряда или требуется изменение прошлой точки.
    OutOfOrder,
    /// Позднее начало попадает в предыдущий полуоткрытый период.
    OverlappingPeriods,
    /// Свеча с тем же началом меняет закрытый период, OHLCV или статус.
    ClosedConflict,
    /// У последней точки с тем же началом изменились календарные сведения.
    PeriodConflict,
    /// У изменяемой или входящей последней точки неизвестный статус.
    UnconfirmedStatus,
    /// Запрошенный состав нельзя выделить по сохранённым свечам.
    SessionsUnavailable,
}

impl fmt::Display for SeriesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::KeyMismatch => "ключ свечи несовместим с рядом",
            Self::DuplicateStart => "исходные свечи начинаются в один момент",
            Self::OutOfOrder => "нарушен порядок истории или изменяется прошлая точка",
            Self::OverlappingPeriods => "периоды свечей пересекаются",
            Self::ClosedConflict => "новое наблюдение расходится с закрытой свечой",
            Self::PeriodConflict => "календарный период последней свечи изменился",
            Self::UnconfirmedStatus => "статус завершённости последней свечи неизвестен",
            Self::SessionsUnavailable => "запрошенный состав сессий недоступен для этого ряда",
        };
        formatter.write_str(message)
    }
}

impl Error for SeriesError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::candles::{
        Adjustment, CandleObservation, CandlePeriod, Ohlc, PriceUnit, SessionKind, TradingSession,
    };
    use crate::instruments::{
        AssetKind, Catalog, CryptoAsset, Instrument, InstrumentId, IssuerLink, TradingKey,
        TradingMode, TradingModeId,
    };
    use crate::provenance::{Date, Moment, Provenance, SourceId};
    use crate::values::{Currency, Decimal, LotSize, Unit};

    const MAIN: SessionComposition = SessionComposition::Only(SessionKind::Main);

    fn date() -> Date {
        "2024-02-29".parse().unwrap()
    }

    fn at(hour: u8, minute: u8) -> Moment {
        Moment::new(date(), hour, minute, 0, 0, 180).unwrap()
    }

    fn session(kind: SessionKind, start: u8, end: u8) -> TradingSession {
        TradingSession::new(date(), kind, at(start, 0), at(end, 0)).unwrap()
    }

    fn main_period(hour: u8) -> CandlePeriod {
        CandlePeriod::exchange_intraday(
            Interval::Hour,
            at(hour, 0),
            MAIN,
            session(SessionKind::Main, 10, 18),
        )
        .unwrap()
    }

    fn key(period: CandlePeriod) -> CandleKey {
        CandleKey {
            trading: TradingKey {
                instrument: InstrumentId::new("DEMO-BOND").unwrap(),
                mode: TradingModeId::new("demo-venue/bonds").unwrap(),
            },
            source: SourceId::new("demo-feed").unwrap(),
            interval: period.interval(),
            sessions: period.sessions(),
            price_unit: PriceUnit::CurrencyPerUnit(Currency::Rub),
            volume_unit: Unit::Security,
            adjustment: Adjustment::AsTraded,
        }
    }

    fn candle(
        key: &CandleKey,
        period: CandlePeriod,
        volume: &str,
        status: CandleStatus,
        received_at: Moment,
    ) -> Candle {
        let kind = match key.volume_unit {
            Unit::Security => AssetKind::Bond,
            Unit::Btc => AssetKind::CryptoPair(CryptoAsset::Btc),
            Unit::Eth => AssetKind::CryptoPair(CryptoAsset::Eth),
        };
        let currency = match key.price_unit {
            PriceUnit::CurrencyPerUnit(currency) => currency,
            PriceUnit::NominalPercent => Currency::Rub,
        };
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
                lot_size: (kind == AssetKind::Bond).then(|| LotSize::new(1).unwrap()),
            })
            .unwrap();
        let price: Decimal = "97.25".parse().unwrap();
        Candle::new(
            &catalog,
            key.clone(),
            period,
            Ohlc {
                open: price,
                close: price,
                high: price,
                low: price,
            },
            volume.parse().unwrap(),
            status,
            CandleObservation {
                provenance: Provenance {
                    source: key.source.clone(),
                    source_reference: None,
                    trading_date: period.trading_date(),
                    event_at: None,
                    published_at: None,
                    received_at,
                },
                source_start: Some(period.start()),
                source_end: None,
            },
        )
        .unwrap()
    }

    #[test]
    fn keeps_gap_and_replaces_last_snapshot_without_accumulating_volume() {
        let ten = main_period(10);
        let noon = main_period(12);
        let key = key(ten);
        let first = candle(&key, ten, "2", CandleStatus::Closed, at(11, 1));
        let open = candle(&key, noon, "3", CandleStatus::Open, at(12, 10));
        let mut series = CandleSeries::new(key.clone(), vec![first.clone(), open]).unwrap();
        assert_eq!(series.candles()[1].volume().amount(), "3".parse().unwrap());

        let closing = candle(&key, noon, "5", CandleStatus::Closed, at(13, 1));
        assert_eq!(series.update(closing.clone()), Ok(SeriesUpdate::Replaced));
        let repeated = candle(&key, noon, "5", CandleStatus::Closed, at(14, 1));
        assert_eq!(series.update(repeated), Ok(SeriesUpdate::Unchanged));

        assert_eq!(series.candles(), &[first.clone(), closing]);
        assert_eq!(series.candles()[0].period().start(), at(10, 0));
        assert_eq!(series.candles()[1].period().start(), at(12, 0));
        assert_eq!(series.candles()[1].volume().amount(), "5".parse().unwrap());
        assert_eq!(series.update(first), Ok(SeriesUpdate::Unchanged));

        let before = series.clone();
        let conflict = candle(&key, noon, "6", CandleStatus::Closed, at(14, 2));
        let earlier_conflict = candle(&key, ten, "1", CandleStatus::Closed, at(14, 3));
        for conflicting in [conflict, earlier_conflict] {
            assert_eq!(series.update(conflicting), Err(SeriesError::ClosedConflict));
        }
        let missing = candle(&key, main_period(11), "1", CandleStatus::Closed, at(14, 4));
        assert_eq!(series.update(missing), Err(SeriesError::OutOfOrder));
        assert_eq!(series, before);
    }

    #[test]
    fn rejects_unsorted_duplicate_and_overlapping_initial_data() {
        let first = main_period(10);
        let key = key(first);
        let first_candle = candle(&key, first, "0", CandleStatus::Closed, at(13, 0));
        let noon = candle(&key, main_period(12), "1", CandleStatus::Open, at(13, 0));
        let overlapping = CandlePeriod::exchange_intraday(
            Interval::Hour,
            at(10, 31),
            MAIN,
            TradingSession::new(date(), SessionKind::Main, at(10, 30), at(18, 30)).unwrap(),
        )
        .unwrap();
        let overlap = candle(&key, overlapping, "1", CandleStatus::Closed, at(13, 0));
        for (next, expected) in [
            (first_candle.clone(), SeriesError::DuplicateStart),
            (overlap.clone(), SeriesError::OverlappingPeriods),
        ] {
            assert_eq!(
                CandleSeries::new(key.clone(), vec![first_candle.clone(), next]),
                Err(expected)
            );
        }
        assert_eq!(
            CandleSeries::new(key.clone(), vec![noon, first_candle.clone()]),
            Err(SeriesError::OutOfOrder)
        );
        let mut series = CandleSeries::new(key, vec![first_candle.clone()]).unwrap();
        assert_eq!(series.update(overlap), Err(SeriesError::OverlappingPeriods));
        assert_eq!(series.candles(), &[first_candle]);
    }

    #[test]
    fn rejects_foreign_keys_at_creation_and_update() {
        let period = main_period(10);
        let expected = key(period);
        let base = candle(&expected, period, "1", CandleStatus::Closed, at(11, 0));
        let mut series = CandleSeries::new(expected.clone(), vec![base.clone()]).unwrap();
        let next = main_period(12);
        let four_hours = CandlePeriod::exchange_intraday(
            Interval::FourHours,
            at(14, 0),
            MAIN,
            session(SessionKind::Main, 10, 18),
        )
        .unwrap();
        let all_hours = CandlePeriod::exchange_intraday(
            Interval::Hour,
            at(15, 0),
            SessionComposition::All,
            session(SessionKind::Main, 10, 18),
        )
        .unwrap();
        let all_day = CandlePeriod::exchange_calendar(
            Interval::Day,
            date(),
            SessionComposition::All,
            &[session(SessionKind::Main, 10, 18)],
        )
        .unwrap();
        let mut wrong_mode = expected.clone();
        wrong_mode.trading.mode = TradingModeId::new("demo-venue/other-regime").unwrap();
        let mut wrong_instrument = expected.clone();
        wrong_instrument.trading.instrument = InstrumentId::new("OTHER-BOND").unwrap();
        for (actual, period) in [
            (
                CandleKey {
                    source: SourceId::new("other-feed").unwrap(),
                    ..expected.clone()
                },
                next,
            ),
            (wrong_mode, next),
            (wrong_instrument, next),
            (
                CandleKey {
                    price_unit: PriceUnit::CurrencyPerUnit(Currency::Cny),
                    ..expected.clone()
                },
                next,
            ),
            (
                CandleKey {
                    price_unit: PriceUnit::NominalPercent,
                    ..expected.clone()
                },
                next,
            ),
            (
                CandleKey {
                    adjustment: Adjustment::Adjusted {
                        method: "fixture-v1".to_owned(),
                    },
                    ..expected.clone()
                },
                next,
            ),
            (key(four_hours), four_hours),
            (key(all_hours), all_hours),
            (key(all_day), all_day),
        ] {
            let foreign = candle(&actual, period, "1", CandleStatus::Closed, at(19, 0));
            assert_eq!(
                CandleSeries::new(expected.clone(), vec![base.clone(), foreign.clone()]),
                Err(SeriesError::KeyMismatch)
            );
            assert_eq!(series.update(foreign), Err(SeriesError::KeyMismatch));
        }
        assert_eq!(series.candles(), &[base]);
    }

    #[test]
    fn keeps_fractional_base_volume_and_rejects_another_base_unit() {
        let period = CandlePeriod::utc(Interval::Hour, at(13, 0)).unwrap();
        let btc = CandleKey {
            price_unit: PriceUnit::CurrencyPerUnit(Currency::Usdt),
            volume_unit: Unit::Btc,
            ..key(period)
        };
        let eth = CandleKey {
            volume_unit: Unit::Eth,
            ..btc.clone()
        };
        let mut series = CandleSeries::new(btc.clone(), vec![]).unwrap();
        assert_eq!(series.key(), &btc);
        let coin = candle(&btc, period, "0.00000001", CandleStatus::Closed, at(14, 0));
        assert_eq!(series.update(coin.clone()), Ok(SeriesUpdate::Appended));
        assert_eq!(
            series.candles()[0].volume().amount(),
            "0.00000001".parse().unwrap()
        );
        assert_eq!(series.candles()[0].volume().unit(), Unit::Btc);
        let foreign = candle(&eth, period, "0.00000001", CandleStatus::Closed, at(14, 0));
        assert_eq!(
            CandleSeries::new(btc, vec![foreign.clone()]),
            Err(SeriesError::KeyMismatch)
        );
        assert_eq!(series.update(foreign), Err(SeriesError::KeyMismatch));
        assert_eq!(series.candles(), &[coin]);
    }

    #[test]
    fn protects_calendar_bounds_and_unconfirmed_points() {
        let period = main_period(12);
        let key = key(period);
        let open = candle(&key, period, "3", CandleStatus::Open, at(12, 10));
        let mut series = CandleSeries::new(key.clone(), vec![open.clone()]).unwrap();
        let short = CandlePeriod::exchange_intraday(
            Interval::Hour,
            at(12, 10),
            MAIN,
            TradingSession::new(date(), SessionKind::Main, at(12, 0), at(12, 30)).unwrap(),
        )
        .unwrap();
        assert_eq!(
            series.update(candle(&key, short, "4", CandleStatus::Closed, at(13, 0))),
            Err(SeriesError::PeriodConflict)
        );
        let unknown = candle(&key, period, "4", CandleStatus::Unknown, at(13, 0));
        assert_eq!(
            series.update(unknown.clone()),
            Err(SeriesError::UnconfirmedStatus)
        );
        assert_eq!(series.candles(), std::slice::from_ref(&open));

        let mut unconfirmed = CandleSeries::new(key.clone(), vec![unknown.clone()]).unwrap();
        assert_eq!(
            unconfirmed.update(unknown.clone()),
            Ok(SeriesUpdate::Unchanged)
        );
        assert_eq!(
            unconfirmed.update(open.clone()),
            Err(SeriesError::UnconfirmedStatus)
        );
        assert_eq!(unconfirmed.candles(), &[unknown]);

        let next = candle(&key, main_period(13), "1", CandleStatus::Open, at(13, 10));
        assert_eq!(series.update(next.clone()), Ok(SeriesUpdate::Appended));
        let older = candle(&key, period, "5", CandleStatus::Closed, at(14, 0));
        assert_eq!(series.update(older), Err(SeriesError::OutOfOrder));
        assert_eq!(series.candles(), &[open, next]);
    }

    #[test]
    fn applies_session_view_without_discarding_source_points() {
        let calendar = [
            session(SessionKind::Morning, 7, 10),
            session(SessionKind::Main, 10, 18),
        ];
        let all = SessionComposition::All;
        let morning =
            CandlePeriod::exchange_intraday(Interval::Hour, at(9, 0), all, calendar[0]).unwrap();
        let main =
            CandlePeriod::exchange_intraday(Interval::Hour, at(10, 0), all, calendar[1]).unwrap();
        let first = candle(&key(morning), morning, "1", CandleStatus::Closed, at(11, 0));
        let second = candle(&key(main), main, "5", CandleStatus::Closed, at(11, 0));
        let series = CandleSeries::new(key(main), vec![first.clone(), second.clone()]).unwrap();
        assert_eq!(
            series.for_sessions(MAIN).unwrap().collect::<Vec<_>>(),
            vec![&second]
        );
        assert_eq!(
            series.for_sessions(all).unwrap().collect::<Vec<_>>(),
            vec![&first, &second]
        );
        assert_eq!(series.candles(), &[first, second]);

        let day = CandlePeriod::exchange_calendar(Interval::Day, date(), all, &calendar).unwrap();
        let daily_candle = candle(&key(day), day, "6", CandleStatus::Closed, at(20, 0));
        let daily = CandleSeries::new(key(day), vec![daily_candle.clone()]).unwrap();
        assert!(matches!(
            daily.for_sessions(MAIN),
            Err(SeriesError::SessionsUnavailable)
        ));
        assert_eq!(
            daily.for_sessions(all).unwrap().collect::<Vec<_>>(),
            vec![&daily_candle]
        );
    }
}
