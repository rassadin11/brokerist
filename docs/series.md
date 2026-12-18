# Ряд свечей и обновление последней точки

[`brokerist_domain::series::CandleSeries`](../crates/domain/src/series.rs) хранит наблюдения одного инструмента и торгового режима. Полный `CandleKey` включает источник, интервал, состав сессий, единицу цены, единицу базового объёма и способ корректировки. Правила отдельных свечей заданы в [контракте OHLCV](candles.md).

## Создание и чтение

- `CandleSeries::new(key, candles)` принимает `Vec<Candle>` с проверенными свечами. Начала должны строго возрастать, а периоды формата `[start, end)` не должны пересекаться. Моменты сравниваются по UTC с точностью до наносекунд. Пустой вектор создаёт ряд с ожидаемым ключом, который будет проверен при добавлении первой свечи.
- `key()` возвращает общий ключ, `candles()` возвращает исходные свечи в порядке открытия. OHLC и базовый объём остаются точными `Decimal` с точностью до 18 знаков после точки. Цена выражена в единицах валюты за штуку, BTC или ETH либо в процентах текущего номинала. Базовый объём выражен в штуках, BTC или ETH. Между 10:00 и 12:00 остаётся пропуск, если на входе две часовые свечи.
- `for_sessions(composition)` возвращает заимствованный итератор в исходном порядке. Запрос состава из ключа показывает весь ряд. Для `All` на 1h и 4h запрос `Only(kind)` выбирает окна одного вида по календарной привязке T009. Окно такого интервала ограничено одной сессией. Свечи и их ключи остаются исходными. Для выбора основной сессии из дневной, недельной или месячной свечи `All`, а также из свечей `Unknown`, нужен отдельный ряд или достаточные исходные наблюдения. При несовместимом запросе возвращается `SessionsUnavailable`.

## Обновление

`update(candle)` сначала сравнивает полный ключ. Затем сверяет начало периода с сохранёнными точками.

| Вход | Результат |
| --- | --- |
| Первая свеча или следующий непересекающийся период | `Appended`. Периоды могут соприкасаться, а пропуски сохраняются. |
| Совпадают период, OHLCV и статус записанной свечи | `Unchanged`. Сохраняется первое наблюдение, даже если изменились время получения или иные сведения о происхождении. |
| Последняя свеча была `Open`, входящая `Open` или `Closed`, календарный период совпадает | `Replaced`. Весь снимок, включая общий объём периода и происхождение, заменяется входящим. |
| Вход противоречит сохранённым данным или требует вставки в историю | Ошибка. Ряд сохраняет прежнее состояние. |

Свежесть открытых снимков определяет вызывающий код. При добавлении следующей точки статусы прежних свечей сохраняются. Сравнение периода учитывает обе границы и календарную привязку. Для закрытой свечи любое расхождение периода, OHLCV или статуса считается конфликтом. Для отличающегося снимка последней точки оба статуса должны быть известны. Полученные от поставщика границы и статус хранятся по контракту T009.

| `SeriesError` | Причина |
| --- | --- |
| `KeyMismatch` | Ключ входящей свечи отличается от ключа ряда. |
| `DuplicateStart` | В исходном ряду повторяется начало соседних свечей. |
| `OutOfOrder` | Исходные начала убывают либо обновление требует вставки в историю или изменения прошлой точки. |
| `OverlappingPeriods` | Позднее начало находится внутри предыдущего периода. |
| `ClosedConflict` | При том же начале изменились период, OHLCV или статус закрытой свечи. |
| `PeriodConflict` | Отличающийся снимок последней точки меняет её календарный период. |
| `UnconfirmedStatus` | Для замены последней точки недостаточно сведений о статусе завершённости. |
| `SessionsUnavailable` | Нужный состав сессий нельзя выделить по сохранённым свечам. |

Построение проверяет ряд за один проход. Добавление и замена проверяют последнюю точку. Повтор или конфликт более ранней точки находится двоичным поиском. Фильтр перебирает ссылки на свечи при чтении.

## Автономный пример

У вымышленной акции из основной сессии есть два часовых наблюдения по Москве. В 10:00 записана закрытая свеча. В 12:00 записана открытая свеча с объёмом 3 штуки. После закрытия её объём равен 5 штукам. Повтор с другим временем получения даёт прежние 5 штук. Попытка записать 6 штук для уже закрытой свечи возвращает конфликт.

```rust
use brokerist_domain::candles::{
    Adjustment, Candle, CandleKey, CandleObservation, CandlePeriod, CandleStatus, Interval,
    Ohlc, PriceUnit, SessionComposition, SessionKind, TradingSession,
};
use brokerist_domain::instruments::{
    AssetKind, Catalog, Instrument, InstrumentId, IssuerLink, TradingKey, TradingMode, TradingModeId,
};
use brokerist_domain::provenance::{Date, Moment, Provenance, SourceId};
use brokerist_domain::series::{CandleSeries, SeriesError, SeriesUpdate};
use brokerist_domain::values::{Currency, LotSize, Unit};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let date: Date = "2024-02-29".parse()?;
    let at = |hour, minute| Moment::new(date, hour, minute, 0, 0, 180);
    let main = TradingSession::new(date, SessionKind::Main, at(10, 0)?, at(18, 0)?)?;
    let sessions = SessionComposition::Only(SessionKind::Main);
    let interval = Interval::Hour;
    let trading = TradingKey {
        instrument: InstrumentId::new("DEMO-SHARE")?,
        mode: TradingModeId::new("demo-venue/shares")?,
    };
    let mut catalog = Catalog::default();
    catalog.insert_instrument(Instrument {
        id: trading.instrument.clone(),
        kind: AssetKind::Share,
        issuer: IssuerLink::Unknown,
    })?;
    catalog.insert_trading_mode(TradingMode {
        key: trading.clone(),
        ticker: "DEMO".to_owned(),
        currency: Currency::Rub,
        lot_size: Some(LotSize::new(1)?),
    })?;
    let key = CandleKey {
        trading,
        source: SourceId::new("demo-feed")?,
        interval,
        sessions,
        price_unit: PriceUnit::CurrencyPerUnit(Currency::Rub),
        volume_unit: Unit::Security,
        adjustment: Adjustment::AsTraded,
    };
    let price = "100.25".parse()?;
    let prices = Ohlc { open: price, high: price, low: price, close: price };
    let snapshot = |hour, amount: &str, status, received_at|
        -> Result<Candle, Box<dyn std::error::Error>> {
        let start = at(hour, 0)?;
        Ok(Candle::new(
            &catalog,
            key.clone(),
            CandlePeriod::exchange_intraday(interval, start, sessions, main)?,
            prices,
            amount.parse()?,
            status,
            CandleObservation {
                provenance: Provenance {
                    source: key.source.clone(),
                    source_reference: None,
                    trading_date: Some(date),
                    event_at: None,
                    published_at: None,
                    received_at,
                },
                source_start: Some(start),
                source_end: None,
            },
        )?)
    };

    let first = snapshot(10, "2", CandleStatus::Closed, at(11, 1)?)?;
    let open = snapshot(12, "3", CandleStatus::Open, at(12, 10)?)?;
    let mut series = CandleSeries::new(key.clone(), vec![first, open])?;
    assert_eq!(series.candles()[1].volume().amount(), "3".parse()?);

    let closed = snapshot(12, "5", CandleStatus::Closed, at(13, 1)?)?;
    let repeat = snapshot(12, "5", CandleStatus::Closed, at(13, 2)?)?;
    let conflict = snapshot(12, "6", CandleStatus::Closed, at(13, 3)?)?;
    assert_eq!(series.update(closed)?, SeriesUpdate::Replaced);
    assert_eq!(series.update(repeat)?, SeriesUpdate::Unchanged);
    assert_eq!(series.update(conflict), Err(SeriesError::ClosedConflict));

    assert_eq!(series.candles().len(), 2);
    assert_eq!(series.candles()[0].period().start(), at(10, 0)?);
    let last = &series.candles()[1];
    assert_eq!(last.period().start(), at(12, 0)?);
    assert_eq!(last.status(), CandleStatus::Closed);
    assert_eq!(last.volume().amount(), "5".parse()?);
    assert_eq!(last.observation().provenance.received_at, at(13, 1)?);
    assert_eq!(series.for_sessions(sessions)?.count(), 2);
    println!("10:00 и 12:00 МСК, {} свечи", series.candles().len());
    println!("Объём 12:00 после повтора и конфликта — {} шт.", last.volume().amount());
    Ok(())
}
```
