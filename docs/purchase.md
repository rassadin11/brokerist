# Сколько облигаций можно купить на заданный бюджет

Функция [`brokerist_analytics::purchase::calculate_purchase(&quote, budget, fixed_fee)`](../crates/analytics/src/purchase.rs) возвращает `Result<Purchase<'_>, BondError>`. Расчёт относится к одному выпуску, торговому режиму и дате расчётов. Размер лота в штуках задаёт режим [котировки](bonds.md). Бюджет и фиксированная комиссия за всю исполненную покупку заданы в [`Money`](values.md) в валюте расчётов.

При текущем номинале 1 000 ₽ и котировке 97 % чистая цена равна 970 ₽ за бумагу. С подтверждённым НКД 10 ₽ покупатель платит 980 ₽ за бумагу и ещё 20 ₽ один раз за исполнение.

| Бюджет, ₽ | Бумаг в лоте | Лотов | Бумаг | Чистая стоимость, ₽ | НКД, ₽ | Комиссия, ₽ | Затраты, ₽ | Остаток, ₽ |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 10 000 | 1 | 10 | 10 | 9 700 | 100 | 20 | 9 820 | 180 |
| 10 000 | 3 | 3 | 9 | 8 730 | 90 | 20 | 8 840 | 1 160 |
| 999 | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 999 |

## Порядок расчёта и округление

1. Получаем полную цену за бумагу через `BondQuote::purchase_price()`. Метод уже включает НКД и проверяет допустимость простой покупки.
2. Если бюджет не превышает комиссию, доступно ноль лотов. Иначе `Money::whole_lots` берёт целую часть отношения `(бюджет − комиссия) / (полная цена × размер лота)`. Число бумаг равно произведению числа лотов и размера лота.
3. Умножаем чистую и полную цены на число бумаг. Их разность в порядке «полная минус чистая» даёт общий НКД. К полной стоимости добавляем комиссию только при ненулевом числе лотов. Из бюджета вычитаем итоговые затраты.

Округляем вниз только число лотов. Денежные операции точны с шагом 10⁻¹⁸ единицы валюты. Даже доля копейки может изменить число доступных лотов. Например, при 97,00001 % от 1 000 ₽, НКД 0,001 ₽ и комиссии 0,0001 ₽ два лота по две бумаги требуют 3 880,0045 ₽. На 3 880,0044 ₽ доступен один лот.

## Результат и передача в расчёт выплат

`Purchase` заимствует исходную котировку. Методы возвращают следующие величины.

| Метод | Содержание |
| --- | --- |
| `quote()` | Ссылка на `BondQuote` с условиями, снимком, режимом и лотом |
| `budget()`, `fixed_fee()` | Исходный бюджет и заданная плата за исполнение |
| `lots()`, `quantity()` | `Lots` и `Quantity` в единице `Unit::Security` |
| `clean_cost()`, `accrued_interest()`, `commission()` | Чистая стоимость, НКД и учтённая комиссия за всю покупку |
| `total()`, `remainder()` | Сумма трёх расходов и неизрасходованный бюджет |

Все денежные результаты имеют тип `Money`. При `lots() == Lots(0)` покупки нет, расходы равны нулю. Для поступлений по исполненной покупке сверь выпуск `quote().terms().instrument()`, дату `quote().settlement().date` и условия с календарём. В затраты входит весь `total()` ровно один раз. Расчёт покупки не подтверждает право на будущие выплаты и не учитывает налоги.

## Ошибки

Сначала проверяется котировка, в том числе при нулевом бюджете. Сохраняются [ошибки цены покупки](bonds.md), включая `UnknownAccruedInterest` при пропуске НКД и `ScenarioAccruedInterest` при оценке. Подтверждённый ноль допустим при положительной полной цене. Несовпадение валют бюджета, комиссии или цены даёт `BondError::Value(ValueError::CurrencyMismatch)`, отрицательная сумма бюджета или комиссии даёт `ValueError::NegativeValue` в той же обёртке. Потеря точности и переполнение, включая количество бумаг сверх `u64`, возвращают соответственно `PrecisionLoss` и `Overflow` внутри `BondError::Value`.

## Автономный пример

```rust
use brokerist_analytics::purchase::calculate_purchase;
use brokerist_domain::{
    bonds::{BondFeatures, BondQuote, BondTerms, CouponType, IssuerCategory, Settlement},
    instruments::{AssetKind, Instrument, InstrumentId, IssuerLink, TradingKey, TradingMode, TradingModeId},
    provenance::{Date, Moment, ObservationValue::*, Provenance, SourceId},
    values::{Currency, LotSize, Lots, Money, NominalPercent, ValueError},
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
    let mut mode = TradingMode {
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
    let quote = BondQuote::new(terms.clone(), &mode, snapshot.clone())?;
    let purchase = calculate_purchase(&quote, rub("10000")?, rub("20")?)?;
    assert_eq!(purchase.lots(), Lots(10));
    assert_eq!(purchase.total(), rub("9820")?);
    assert_eq!(purchase.remainder(), rub("180")?);

    let skipped = calculate_purchase(&quote, rub("999")?, rub("20")?)?;
    assert_eq!(skipped.lots(), Lots(0));
    assert_eq!(skipped.commission(), rub("0")?);
    assert_eq!(skipped.remainder(), rub("999")?);

    mode.lot_size = Some(LotSize::new(3)?);
    let larger_lot = BondQuote::new(terms, &mode, snapshot)?;
    let purchase = calculate_purchase(&larger_lot, rub("10000")?, rub("20")?)?;
    assert_eq!(purchase.lots(), Lots(3));
    assert_eq!(purchase.quantity().amount(), "9".parse()?);
    assert_eq!(purchase.total(), rub("8840")?);
    assert_eq!(purchase.remainder(), rub("1160")?);
    Ok(())
}
```
