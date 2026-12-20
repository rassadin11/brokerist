# Календарь выплат и остаток номинала

Модуль [`brokerist_domain::schedule`](../crates/domain/src/schedule.rs) строит график одного выпуска в валюте номинала **за одну бумагу**. Все денежные суммы используют [`Money`](values.md) с точностью до 18 знаков после точки, без округления до копеек. Число бумаг, затраты на покупку и прибыль относятся к T019.

## Исходные данные и остаток

`BondSchedule::new(terms, events)` принимает [`BondTerms`](bonds.md) и `Vec<BondEvent>` в любом порядке. Передай один согласованный снимок от одного поставщика со всей историей возвратов с выпуска. Для каждой строки нужны идентификатор выпуска `instrument`, календарная дата `date`, вид `kind`, сумма `amount`, граница права `last_eligible_settlement` и [`provenance`](provenance.md). Адаптер сверяет версии, полноту графика и единицы по [исследованию T002](sources/bonds/README.md).

`terms()` возвращает исходные условия. `entries()` выдаёт срез `ScheduleEntry` по возрастанию даты, а внутри дня в порядке таблицы. В каждой строке сохранены исходное событие `event` и остаток долга сразу после него `remaining`.

| `EventKind` | Значение суммы | Изменение долга |
| --- | --- | --- |
| `Coupon` | Купон | Нет |
| `Amortization` | Возврат части номинала | Вычитается |
| `Redemption` | Последняя выплата долга | Вычитается только указанная сумма |
| `Offer` | Условная денежная цена выкупа | Нет, выкуп по оферте требует отдельного сценария |

`remaining_before(date)` даёт остаток до всех событий даты, `remaining()` — после последнего события. До первого возврата долг равен начальному номиналу. Для неполного погашения виден невыплаченный остаток. Дата погашения из справочника сама по себе не создаёт платёж.

Статусы сумм и остатков заданы `ObservationValue<Money>`. Подтверждённый ноль сохраняется как `Confirmed`. Сценарный возврат даёт `Scenario` для остатка и последующих остатков. При неизвестном возврате остаток с этой строки остаётся `Unknown`, даже при наличии сценария. Из начального номинала всё ещё вычитаются известные и сценарные возвраты для проверки превышения возможного остатка. Неизвестный купон не меняет статус долга.

## Право покупателя

`BondEvent::entitlement(settlement)` сравнивает дату расчётов с последней датой расчётов, которая даёт право на платёж. Адаптер передаёт эту границу только по подтверждённому правилу выпуска. Подстановка даты выплаты или сырой даты фиксации без проверки смысла поля недопустима.

| Событие | `Entitlement` | Входит в `buyer_payments` |
| --- | --- | --- |
| Оферта или выплата до расчётов | `Ineligible` | Нет |
| Выплата в дату расчётов или позже, граница уже прошла | `Ineligible` | Нет |
| Такая же выплата, расчёты до границы или в саму границу | `Eligible` | Да |
| Такая же выплата, граница неизвестна (`None`) | `Unknown` | Да, для объяснения неопределённости |

`buyer_payments(&quote)?` проверяет совпадение выпуска, начального номинала и признаков, затем сверяет подтверждённый остаток на **начало даты расчётов** с `quote.settlement().current_nominal`. При событиях в день расчётов адаптер должен подтвердить применимость именно такого снимка. Метод возвращает итератор пар `(&BondEvent, Entitlement)` в порядке календаря. Право покупателя не влияет на уменьшение долга выпуска.

Для точного итога T019 нужны `Eligible` и `Confirmed` у каждой отобранной выплаты, поддерживаемые условия, полное покрытие графика и полный возврат долга. Неизвестные права и суммы, сценарии и неполное погашение требуют явного объяснения. Нулевой остаток сам по себе не доказывает полноту купонов или право покупателя на весь номинал.

## Автономный пример

10 января купон 40 ₽ сохраняет долг в 1 000 ₽, амортизация 200 ₽ оставляет 800 ₽. Для покупателя с расчётами 11 января остаются купон 32 ₽ и погашение 800 ₽. Оферта 16 января сохраняется в календаре.

```rust
use brokerist_domain::{
    bonds::{BondFeatures, BondQuote, BondTerms, CouponType, IssuerCategory, Settlement},
    instruments::{AssetKind, Instrument, InstrumentId, IssuerLink, TradingKey, TradingMode, TradingModeId},
    provenance::{Date, Moment, ObservationValue::Confirmed, Provenance, SourceId},
    schedule::{BondEvent, BondSchedule, Entitlement, EventKind::*},
    values::{Currency, LotSize, Money, NominalPercent},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let day = |d| Date::new(2027, 1, d).unwrap();
    let rub = |s: &str| Money { amount: s.parse().unwrap(), currency: Currency::Rub };
    let source = Provenance {
        source: SourceId::new("demo")?, source_reference: Some("demo/B1".into()),
        trading_date: Some(day(8)), event_at: None, published_at: None,
        received_at: Moment::new(day(8), 15, 0, 0, 0, 180)?,
    };
    let bond = Instrument {
        id: InstrumentId::new("B1")?, kind: AssetKind::Bond, issuer: IssuerLink::Unknown,
    };
    let features = BondFeatures {
        issuer_category: IssuerCategory::Corporate, coupon: CouponType::Variable,
        amortizing: Some(true), has_offer: Some(true), indexed_nominal: Some(false),
        substitution: Some(false), currency_linked: Some(false),
    };
    let terms = BondTerms::new(&bond, rub("1000"), features, source.clone())?;
    let mode = TradingMode {
        key: TradingKey { instrument: bond.id.clone(), mode: TradingModeId::new("main")? },
        ticker: "ORION".into(), currency: Currency::Rub, lot_size: Some(LotSize::new(3)?),
    };
    let quote = BondQuote::new(terms.clone(), &mode, Settlement {
        date: day(11), current_nominal: rub("800"), clean_percent: NominalPercent::new("97".parse()?)?,
        accrued_interest: Confirmed(rub("10")), provenance: source.clone(),
    })?;
    let event = |d, kind, amount, last| BondEvent {
        instrument: bond.id.clone(), date: day(d), kind, amount: Confirmed(rub(amount)),
        last_eligible_settlement: last, provenance: source.clone(),
    };
    let schedule = BondSchedule::new(terms, vec![
        event(10, Coupon, "40", Some(day(9))),
        event(10, Amortization, "200", Some(day(9))),
        event(16, Offer, "800", None),
        event(24, Coupon, "32", Some(day(22))),
        event(24, Redemption, "800", Some(day(22))),
    ])?;
    assert_eq!(schedule.entries()[0].remaining, Confirmed(rub("1000")));
    assert_eq!(schedule.remaining_before(day(11)), Confirmed(rub("800")));
    assert_eq!(schedule.entries()[2].remaining, Confirmed(rub("800")));
    assert_eq!(schedule.remaining(), Confirmed(rub("0")));
    let payments: Vec<_> = schedule.buyer_payments(&quote)?
        .map(|(e, right)| (e.kind, e.amount, right)).collect();
    assert_eq!(payments, [
        (Coupon, Confirmed(rub("32")), Entitlement::Eligible),
        (Redemption, Confirmed(rub("800")), Entitlement::Eligible),
    ]);
    Ok(())
}
```

## Ошибки ScheduleError

| Вариант | Причина |
| --- | --- |
| `UnsupportedIndexation` | Отсутствие индексации не подтверждено. В модели нет пересмотра базы долга. |
| `InstrumentMismatch`, `MixedSources` | Чужой выпуск или несколько источников событий. |
| `ContradictoryTerms` | Противоречие признакам выпуска, например амортизация при `Some(false)`, либо расхождение условий с котировкой. |
| `InvalidCutoff` | Граница права позже платежа или указана для оферты. |
| `DuplicateEvent` | Для одного выпуска повторены дата и вид, включая совпадающие записи. Две разные выплаты одного вида в один день в этой модели не поддерживаются. |
| `AfterRedemption` | Есть событие после последней выплаты долга или исчерпания остатка в порядке календаря. |
| `ExcessPrincipal` | Возврат превышает доступный остаток. |
| `UnverifiedNominal` | На начало даты расчётов остаток неизвестен, сценарный или отличается от снимка. |
| `Value(ValueError)` | Отрицательная сумма, другая валюта или ошибка точной арифметики, в том числе для сценария. |
