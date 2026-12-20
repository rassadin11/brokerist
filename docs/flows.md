# Поступления до погашения и прибыль за срок

У вымышленного выпуска B1 купоны и возврат долга дают 11 000 ₽ за десять бумаг. Полные затраты на покупку составляют 9 820 ₽. **Прибыль за срок до налогов равна 1 180 ₽**, если выплаты состоятся по графику.

| Дата | Событие | За бумагу, ₽ | Покупателю за позицию, ₽ |
| --- | --- | ---: | ---: |
| 10.01.2027 | Купон до даты расчётов 11.01.2027 | 50 | Не причитается |
| 10.07.2027 | Купон | 50 | 500 |
| 10.01.2028 | Купон | 50 | 500 |
| 10.01.2028 | Погашение | 1 000 | 10 000 |

Бюджет 10 000 ₽, лот в одну бумагу, чистая цена 97 % от 1 000 ₽, НКД 10 ₽ за бумагу и комиссия 20 ₽ за покупку дают 10 × (970 + 10) + 20 = 9 820 ₽. Остаток 180 ₽ остаётся у покупателя и в поступления по облигациям не входит. При бюджете 999 ₽ лот недоступен, все деньги остаются у покупателя. При неизвестной сумме июльского купона для десяти бумаг сохраняются данные о покупке и календарь, точные поступления за срок и прибыль недоступны.

## Контракт

[`brokerist_analytics::flows::calculate_flows(&purchase, &schedule, coverage)`](../crates/analytics/src/flows.rs) возвращает `Result<Flows<'_>, FlowError>`. Расчёт требует исполненной [покупки](purchase.md) и совместимого [календаря](schedule.md) в одной валюте. Поддерживается фиксированный купон при подтверждённом отсутствии амортизации и оферты. Отсутствие индексации, замещения и валютной привязки проверяет [цена покупки](bonds.md).

Передавай `Coverage::Complete`, только если подтверждены полнота списка событий до погашения и согласованность снимков. При возможных пропусках используй `Coverage::Unverified`. Наличие погашения не доказывает полноту списка купонов. Статус суммы каждого события передаётся отдельно, поэтому полный список может включать неизвестный купон. Для строк за день расчётов требуется применимость снимка на начало дня.

1. `schedule.buyer_payments(purchase.quote())` сверяет выпуск, условия и текущий номинал. Прошлые события и выплаты с истёкшим правом исключаются. По оставшимся событиям нужны `Eligible` на дату расчётов и `Confirmed` для суммы, включая подтверждённый ноль.
2. `Flows.payments` содержит строки `Payment` по возрастанию даты, купон перед погашением в один день. Поле `event` ссылается на исходную строку с датой, видом, суммой за бумагу и источником. Поле `amount` равно сумме за бумагу, умноженной на число бумаг `purchase.quantity().amount()`. Поля `purchase` и `schedule` результата ссылаются на исходные данные.
3. `coupons` даёт сумму купонов, `principal` — единственное погашение. Нужны подтверждённый нулевой остаток долга и право покупателя на это погашение. `total = coupons + principal`. Прибыль `profit = total − purchase.total()` может быть отрицательной. НКД и комиссия входят в затраты один раз.

Все денежные результаты используют [`Money`](values.md) с шагом 10⁻¹⁸ единицы валюты. Нет округления до копеек, конвертации, налогов, годовой доходности, продажи или реинвестирования.

## Когда точного итога нет

При ошибке показывай её причину вместо прежнего результата. Для просмотра исходных строк доступны `schedule.entries()`. При нескольких проблемах функция возвращает первую обнаруженную.

| Вариант `FlowError` | Причина |
| --- | --- |
| `NoPurchase` | Ноль купленных лотов |
| `Schedule(ScheduleError)` | Другой выпуск, несовпадение условий или неприменимый остаток на начало даты расчётов |
| `UnsupportedCoupon`, `UnsupportedAmortization`, `UnsupportedOffer` | Не подтверждены условия простого выпуска |
| `UnverifiedCoverage` | Полнота списка событий не подтверждена |
| `UnknownEntitlement(date, kind)` | Неизвестно право на выплату |
| `UnknownAmount(date, kind)`, `ScenarioAmount(date, kind)` | Сумма неизвестна либо задана только сценарием |
| `IncompleteRedemption` | Полный возврат долга не подтверждён, в том числе при пустом графике |
| `NoRedemptionRight` | Долг погашается, но право на погашение уже истекло |
| `Value(ValueError)` | Ошибка точной арифметики, в том числе переполнение |

## Автономный пример

Для вымышленного B1 правило выпуска явно разрешает расчёты до даты каждого платежа включительно. У реального выпуска границу права подтверждает адаптер.

```rust
use brokerist_analytics::flows::{calculate_flows, Coverage, FlowError};
use brokerist_domain::schedule::{BondEvent, BondSchedule, EventKind::*};
use brokerist_analytics::purchase::calculate_purchase;
use brokerist_domain::{
    bonds::{BondFeatures, BondQuote, BondTerms, CouponType, IssuerCategory, Settlement},
    instruments::{AssetKind, Instrument, InstrumentId, IssuerLink, TradingKey, TradingMode, TradingModeId},
    provenance::{Date, Moment, ObservationValue::*, Provenance, SourceId},
    values::{Currency, LotSize, Money, NominalPercent, ValueError},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let rub = |s: &str| -> Result<Money, ValueError> {
        Ok(Money { amount: s.parse()?, currency: Currency::Rub })
    };
    let trade_date: Date = "2027-01-08".parse()?;
    let source = Provenance {
        source: SourceId::new("demo-venue")?,
        source_reference: Some("demo/main/B1".into()),
        trading_date: Some(trade_date),
        event_at: None,
        published_at: None,
        received_at: Moment::new(trade_date, 15, 0, 0, 0, 180)?,
    };
    let bond = Instrument {
        id: InstrumentId::new("B1")?,
        kind: AssetKind::Bond,
        issuer: IssuerLink::Unknown,
    };
    let mode = TradingMode {
        key: TradingKey { instrument: bond.id.clone(), mode: TradingModeId::new("demo/main")? },
        ticker: "ORION".into(),
        currency: Currency::Rub,
        lot_size: Some(LotSize::new(1)?),
    };
    let features = BondFeatures {
        issuer_category: IssuerCategory::Corporate,
        coupon: CouponType::Fixed,
        amortizing: Some(false),
        has_offer: Some(false),
        indexed_nominal: Some(false),
        substitution: Some(false),
        currency_linked: Some(false),
    };
    let terms = BondTerms::new(&bond, rub("1000")?, features, source.clone())?;
    let snapshot = Settlement {
        date: "2027-01-11".parse()?,
        current_nominal: rub("1000")?,
        clean_percent: NominalPercent::new("97".parse()?)?,
        accrued_interest: Confirmed(rub("10")?),
        provenance: source,
    };
    let quote = BondQuote::new(terms.clone(), &mode, snapshot)?;
    let purchase = calculate_purchase(&quote, rub("10000")?, rub("20")?)?;
    let event = |date, kind, amount| BondEvent {
        instrument: bond.id.clone(), date, kind, amount,
        last_eligible_settlement: Some(date),
        provenance: terms.provenance().clone(),
    };
    let july = "2027-07-10".parse()?;
    let maturity = "2028-01-10".parse()?;
    let mut events = vec![
        event("2027-01-10".parse()?, Coupon, Confirmed(rub("50")?)),
        event(july, Coupon, Confirmed(rub("50")?)),
        event(maturity, Coupon, Confirmed(rub("50")?)),
        event(maturity, Redemption, Confirmed(rub("1000")?)),
    ];
    let schedule = BondSchedule::new(terms.clone(), events.clone())?;
    let flows = calculate_flows(&purchase, &schedule, Coverage::Complete)?;
    assert_eq!(flows.payments.len(), 3);
    assert_eq!(flows.coupons, rub("1000")?);
    assert_eq!(flows.principal, rub("10000")?);
    assert_eq!(flows.total, rub("11000")?);
    assert_eq!(flows.profit, rub("1180")?);

    let skipped = calculate_purchase(&quote, rub("999")?, rub("20")?)?;
    assert_eq!(calculate_flows(&skipped, &schedule, Coverage::Complete),
        Err(FlowError::NoPurchase));
    events[1].amount = Unknown;
    let missing = BondSchedule::new(terms, events)?;
    assert_eq!(calculate_flows(&purchase, &missing, Coverage::Complete),
        Err(FlowError::UnknownAmount(july, Coupon)));
    Ok(())
}
```
