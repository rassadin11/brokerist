# Свечи OHLCV и границы интервалов

Модуль [`brokerist_domain::candles`](../crates/domain/src/candles.rs) проверяет одну свечу с происхождением из [T007](provenance.md), парой «инструмент и торговый режим» из [T008](instruments.md) и точными [единицами T006](values.md). Состав сессий хранится отдельно от режима по [решению 004](decisions/004-market-history.md).

## Интервалы и торговый календарь

Каждый `CandlePeriod` имеет включённое начало `start()` и исключённый конец `end()`. Моменты сравниваются по UTC с точностью до наносекунд. Приложение может показывать их по московскому времени, не меняя границ. Метод `interval()` возвращает `Interval`.

| Интервал | Криптопары, `CandlePeriod::utc(interval, at)` | РФ, календарь торгового режима |
| --- | --- | --- |
| 1h, `Hour` | Целый час UTC. | `exchange_intraday(interval, at, sessions, session)` отсчитывает часовые блоки с открытия переданной сессии. |
| 4h, `FourHours` | 00:00, 04:00, 08:00, 12:00, 16:00 и 20:00 UTC. | Тот же метод отсчитывает блоки по четыре часа с открытия сессии. |
| 1d, `Day` | От одной полуночи UTC до следующей. | `exchange_calendar(interval, date, sessions, calendar)` использует подходящие сессии выбранной торговой даты. |
| 1w, `Week` | От понедельника 00:00 UTC до следующего понедельника. | Тот же метод берёт сессии по торговым датам с понедельника по воскресенье. |
| 1M, `Month` | От первого числа 00:00 UTC до первого числа следующего месяца. | Тот же метод берёт сессии по торговым датам календарного месяца. |

`TradingSession::new(trading_date, kind, start, end)` принимает одну сессию с положительной длительностью. Адаптер выбирает календарь нужного режима и передаёт границы с часовым смещением каждой метки. Торговая дата может отличаться от местной даты открытия. Внутридневное окно заканчивается не позже конца сессии, последний блок может быть короче. На точной границе между двумя блоками выбирается следующий блок. Момент на конце переданной сессии даёт `NoSession`. Внутренние границы блоков возвращаются в UTC, совпадающие с границами сессии сохраняют календарное смещение.

Для дня, недели и месяца адаптер передаёт полный календарь нужного периода в порядке открытия сессий без перекрытий и с неубывающими торговыми датами. Окно начинается с открытия первой подходящей сессии и заканчивается закрытием последней. Окно может включать торговые перерывы. Сведения о них остаются во входном календаре. Достоверность и полноту календаря проверяет вызывающий код. За пределами допустимых дат месячная или другая граница возвращает `Time`. Методы `trading_date()` и `session_kind()` возвращают сведения о календарной привязке, если они заданы для данного интервала.

`SessionComposition::Only(SessionKind)` выбирает `Morning`, `Main`, `Evening` или `Weekend`. `All` включает все сессии режима. `Unknown` сохраняет неизвестный состав исходной свечи. Для `Unknown` адаптер передаёт сессию или календарь, задающие известную сетку, даже если поставщик не раскрывает состав OHLCV. Для выбора основной сессии при `All` или `Unknown` нужен отдельный ряд или достаточные исходные наблюдения. Круглосуточные свечи имеют `Continuous`. Внутридневной период с `All` может хранить вид сессии, в которой лежит блок. `All` при этом обозначает состав ряда.

## Одна свеча

- `Candle::new(&catalog, key, period, prices, volume, status, observation)` хранит неизменяемые метаданные и данные. Методы `key()`, `period()`, `prices()`, `volume()`, `status()` и `observation()` возвращают сохранённые значения.
- `CandleKey` содержит `TradingKey`, `SourceId`, интервал, состав сессий, единицу цены, единицу объёма и поправку. `Adjustment::AsTraded` обозначает исходную шкалу, `Adjusted { method }` хранит непустой идентификатор метода с базой или версией при наличии, `Unknown` означает неизвестное состояние. Идентификаторы сравниваются точно.
- `Ohlc` содержит четыре `Decimal` в общей единице цены. `CurrencyPerUnit(currency)` означает сумму в валюте за одну бумагу, BTC или ETH, как указано в `volume_unit`. `NominalPercent` означает проценты текущего номинала выпуска без конверсии в денежную цену. Для криптопар цена задаётся в USDT и базовый объём в BTC или ETH. Конструктор сверяет тип инструмента, единицу объёма и валюту с каталогом. Цену в процентах он принимает для облигаций. Цены неотрицательны, минимум и максимум охватывают открытие и закрытие. Количество бумаг целое, объём BTC и ETH может быть дробным. Подтверждённый ноль сохраняется. Точность `Decimal` составляет до 18 знаков после точки, округления и перевода лотов здесь нет.
- `CandleStatus` хранит `Open`, `Closed` или `Unknown`. Адаптер устанавливает статус по свидетельству поставщика или документированному правилу. Истечение календарного периода само по себе статус не меняет.
- `CandleObservation` хранит `Provenance` с источником, временем события и получения, а также необязательные исходные метки start и end в полях `source_start` и `source_end`. Последняя может быть включительной и предшествовать календарной границе. Сохраняются наносекунды и исходное смещение. Числовые равенства `Moment` используют UTC. Если исходная строка или точность метки существенны, адаптер сохраняет ссылку на запись в `source_reference`. Две исходные метки не могут идти в обратном порядке. Источник `Provenance` обязан совпасть с ключом, а торговая дата при наличии с обеих сторон должна совпасть с календарной.

Для T010 сравнивай ключ целиком, используй `period().start()` как момент открытия и `period().end()` для проверки границ. Порядок исходных свечей проверяется при построении ряда. Повтор наблюдения с новым временем получения может иметь те же период, OHLCV и статус. Сравнение `Candle` целиком включает происхождение, поэтому сопоставляй рыночное содержимое отдельно от времени получения. Для T020 обе криптопары используют один способ построения UTC-границ с разными базовыми единицами объёма.

## Пример

Синтетическая сессия открывается 29 февраля 2024 года в 10:15 по Москве и закрывается в 16:45. Во втором четырёхчасовом блоке наблюдается облигация по 97,25 % номинала с нулевым объёмом. Для ETH/USDT проверяется отличие исходного закрытия от календарного и сохранение дробного объёма.

```rust
use brokerist_domain::candles::{
    Adjustment, Candle, CandleKey, CandleObservation, CandlePeriod, CandleStatus, Interval,
    Ohlc, PriceUnit, SessionComposition, SessionKind, TradingSession,
};
use brokerist_domain::instruments::{
    AssetKind, Catalog, CryptoAsset, Instrument, InstrumentId, IssuerLink, TradingKey, TradingMode,
    TradingModeId,
};
use brokerist_domain::provenance::{Date, Moment, Provenance, SourceId};
use brokerist_domain::values::{Currency, Decimal, LotSize, Unit};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let date: Date = "2024-02-29".parse()?;
    let msk = |hour, minute| Moment::new(date, hour, minute, 0, 0, 180);
    let utc = |hour, minute| Moment::new(date, hour, minute, 0, 0, 0);
    let main = TradingSession::new(date, SessionKind::Main, msk(10, 15)?, msk(16, 45)?)?;
    let period = CandlePeriod::exchange_intraday(
        Interval::FourHours,
        msk(15, 0)?,
        SessionComposition::Only(SessionKind::Main),
        main,
    )?;
    assert_eq!(period.start(), msk(14, 15)?);
    assert_eq!(period.end(), msk(16, 45)?);

    let bond_trading = TradingKey {
        instrument: InstrumentId::new("B1")?,
        mode: TradingModeId::new("demo-venue/bonds")?,
    };
    let eth_trading = TradingKey {
        instrument: InstrumentId::new("ETHUSDT")?,
        mode: TradingModeId::new("demo-venue/spot")?,
    };
    let mut catalog = Catalog::default();
    for (trading, kind, currency, lot_size) in [
        (&bond_trading, AssetKind::Bond, Currency::Rub, Some(LotSize::new(1)?)),
        (&eth_trading, AssetKind::CryptoPair(CryptoAsset::Eth), Currency::Usdt, None),
    ] {
        catalog.insert_instrument(Instrument {
            id: trading.instrument.clone(),
            kind,
            issuer: IssuerLink::Unknown,
        })?;
        catalog.insert_trading_mode(TradingMode {
            key: trading.clone(),
            ticker: trading.instrument.as_str().to_owned(),
            currency,
            lot_size,
        })?;
    }

    let source = SourceId::new("demo-venue")?;
    let prices = Ohlc {
        open: "97.25".parse()?,
        high: "99".parse()?,
        low: "96".parse()?,
        close: "98".parse()?,
    };
    let bond = Candle::new(
        &catalog,
        CandleKey {
            trading: bond_trading,
            source: source.clone(),
            interval: period.interval(),
            sessions: period.sessions(),
            price_unit: PriceUnit::NominalPercent,
            volume_unit: Unit::Security,
            adjustment: Adjustment::Unknown,
        },
        period,
        prices,
        Decimal::ZERO,
        CandleStatus::Closed,
        CandleObservation {
            provenance: Provenance {
                source: source.clone(),
                source_reference: Some("example-bond".to_owned()),
                trading_date: Some(date),
                event_at: None,
                published_at: None,
                received_at: msk(17, 0)?,
            },
            source_start: Some(msk(14, 15)?),
            source_end: Some(msk(16, 45)?),
        },
    )?;
    assert_eq!(bond.prices().open, "97.25".parse()?);
    assert_eq!(bond.volume().amount(), Decimal::ZERO);

    let spot_period = CandlePeriod::utc(Interval::FourHours, utc(12, 0)?)?;
    let eth = Candle::new(
        &catalog,
        CandleKey {
            trading: eth_trading,
            source: source.clone(),
            interval: spot_period.interval(),
            sessions: spot_period.sessions(),
            price_unit: PriceUnit::CurrencyPerUnit(Currency::Usdt),
            volume_unit: Unit::Eth,
            adjustment: Adjustment::AsTraded,
        },
        spot_period,
        prices,
        "0.40000001".parse()?,
        CandleStatus::Closed,
        CandleObservation {
            provenance: Provenance {
                source,
                source_reference: Some("example-eth".to_owned()),
                trading_date: None,
                event_at: None,
                published_at: None,
                received_at: utc(16, 1)?,
            },
            source_start: Some(utc(12, 0)?),
            source_end: Some(utc(15, 58)?),
        },
    )?;
    assert_eq!(eth.volume().amount(), "0.40000001".parse()?);
    assert_eq!(eth.volume().unit(), Unit::Eth);
    assert_eq!(eth.period().end(), utc(16, 0)?);
    assert_eq!(eth.observation().source_end, Some(utc(15, 58)?));
    Ok(())
}
```

## Ошибки

| `CandleError` | Причина |
| --- | --- |
| `InvalidBounds` | Конец сессии совпадает с началом или предшествует ему, либо исходные метки свечи идут в обратном порядке. |
| `InvalidInterval`, `InvalidSessions` | Метод построения не принимает заданный интервал или состав сессий несовместим с календарём либо видом инструмента. |
| `InvalidCalendar`, `NoSession` | Календарь пересекается или нарушает порядок, либо выбранный момент, период или состав не содержит подходящей сессии. |
| `Time` | Граница не представима в `Date` или `Moment`. |
| `PeriodMismatch`, `SourceMismatch`, `TradingDateMismatch` | Ключ, период и происхождение противоречат друг другу. |
| `UnknownTradingMode` | Пара инструмента и режима отсутствует в каталоге. |
| `InvalidUnits`, `EmptyAdjustmentMethod` | Цена или базовый объём не согласованы с каталогом либо не указан метод коррекции. |
| `InvalidOhlc`, `NegativePrice` | Открытие или закрытие за пределами минимума и максимума либо цена отрицательна. |
| `Volume` | Недопустимый базовый объём, например отрицательное или дробное число бумаг. |
