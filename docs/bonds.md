# Условия выпуска и цена одной облигации

Модуль [`brokerist_domain::bonds`](../crates/domain/src/bonds.rs) связывает выпуск с режимом из [каталога](instruments.md). Суммы выражены в единицах валюты за одну бумагу. Размер лота и количество бумаг в расчёт цены не входят.

При начальном номинале 1 000 ₽ и остатке 800 ₽ чистая котировка 97 % даёт 800 × 97 / 100 = 776 ₽. Подтверждённый НКД 10 ₽ увеличивает цену покупки до **786 ₽ за бумагу** до комиссии.

## Автономный пример

```rust
use brokerist_domain::{
    bonds::{BondError, BondFeatures, BondQuote, BondTerms, CouponType, IssuerCategory, Settlement},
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
        lot_size: Some(LotSize::new(3)?),
    };
    let features = BondFeatures {
        issuer_category: IssuerCategory::Corporate,
        coupon: CouponType::Variable,
        amortizing: Some(true),
        has_offer: Some(true),
        indexed_nominal: Some(false),
        substitution: Some(false),
        currency_linked: Some(false),
    };
    let terms = BondTerms::new(&bond, rub("1000")?, features, source.clone())?;
    let mut snapshot = Settlement {
        date: "2027-01-11".parse()?,
        current_nominal: rub("800")?,
        clean_percent: NominalPercent::new("97".parse()?)?,
        accrued_interest: Confirmed(rub("10")?),
        provenance: source,
    };
    let quote = BondQuote::new(terms.clone(), &mode, snapshot.clone())?;
    assert_eq!(quote.clean_price()?.money(), rub("776")?);
    assert_eq!(quote.dirty_price()?.money(), rub("786")?);
    assert_eq!(quote.purchase_price()?.money(), rub("786")?);
    assert_eq!(quote.lot_size().get(), 3);

    snapshot.accrued_interest = Unknown;
    let missing = BondQuote::new(terms.clone(), &mode, snapshot.clone())?;
    assert_eq!(missing.clean_price()?.money(), rub("776")?);
    assert_eq!(missing.purchase_price(), Err(BondError::UnknownAccruedInterest));

    snapshot.accrued_interest = Confirmed(rub("0")?);
    let zero = BondQuote::new(terms, &mode, snapshot)?;
    assert_eq!(zero.purchase_price()?.money(), rub("776")?);
    Ok(())
}
```

## От выпуска к снимку

1. `BondTerms::new(&instrument, initial_nominal, features, provenance)` принимает запись `AssetKind::Bond` и подтверждённый начальный номинал в `Money`. Доступ к данным дают `instrument()` (идентификатор), `initial_nominal()`, `features()` и `provenance()`. Категория эмитента не доказывает связь с компанией. Для перехода от акции нужна подтверждённая связь из каталога.
2. `BondFeatures` задаёт независимые признаки. `IssuerCategory` различает федерального, регионального, муниципального, корпоративного, иного и неизвестного эмитента. `CouponType` различает бескупонный выпуск, фиксированный, переменный, плавающий, иной и неизвестный тип купона. Для индексации номинала, амортизации, оферты, замещения и валютной привязки `Some(true)` подтверждает наличие, `Some(false)` отсутствие, `None` означает пропуск. Оферта как признак не подтверждает выкуп.
3. `Settlement` содержит единую календарную дату расчётов `date`, подтверждённый текущий номинал `current_nominal`, чистую котировку `clean_percent` в процентах от него, НКД `accrued_interest` и [происхождение](provenance.md). До создания снимка адаптер сверяет выпуск, режим, дату применимости каждого значения, лот на эту дату и единицы по [исследованию T002](sources/bonds/README.md). Торговая дата и момент получения сохраняются отдельно. При отсутствии текущего номинала или котировки снимок не создают. Номинал может отличаться от начального в том числе из-за индексации. Проверку истории возврата долга выполняет календарь T015.
4. `BondQuote::new(terms, &mode, settlement)` проверяет согласованность и сохраняет условия, режим и снимок. Методы `terms()`, `mode()`, `lot_size()`, `settlement_currency()` и `settlement()` возвращают условия, идентификатор режима, число бумаг за лот, валюту расчётов из режима и входные данные. Для связи с календарём и покупкой сохраняй как минимум `quote.terms().instrument()` и `quote.settlement().date`.

## Точность и простая покупка T018

- `clean_price()` даёт [`UnitPrice`](values.md) в валюте текущего номинала за `Unit::Security`. Котировка 97 означает 97 %, допустимы значения выше 100. Расчёт выполняет `NominalPercent::price`.
- `dirty_price()` возвращает чистую цену плюс подтверждённый НКД в той же валюте. При другом коде валюты расчётов можно сохранить котировку и показать чистую цену в валюте номинала. Конвертации нет. Отсутствие НКД, включая неподтверждённый ноль источника, передают как `ObservationValue::Unknown`, оценку как `Scenario(amount)`. Только `Confirmed(amount)` допускает точное сложение, включая ноль.
- `purchase_price()` дополнительно требует положительную полную цену и подтверждённое отсутствие индексации, замещения и валютной привязки. Для обычной покупки достаточно известного остатка долга и НКД на дату расчётов. Амортизация, оферта и переменный купон сами по себе не мешают расчёту затрат. Из цены нельзя вывести право на платёж или точный итог до погашения.
- T018 использует `quote.purchase_price()?` с `quote.lot_size()`, проверяет валюты бюджета и комиссии и учитывает комиссию отдельно. Для разбивки расходов доступны `clean_price()` и `settlement().accrued_interest`. НКД уже включён в полную цену. Денежные операции точны до 18 знаков после точки, без округления до копеек.

## Ошибки BondError

| Вариант | Причина |
| --- | --- |
| `NotBond`, `InstrumentMismatch`, `MissingLotSize` | Другой вид актива, несовпадение выпусков или отсутствие размера лота. |
| `InvalidNominal` | Начальный либо текущий номинал неположителен. Нулевой остаток после погашения относится к календарю. |
| `UnknownAccruedInterest`, `ScenarioAccruedInterest` | НКД отсутствует или задан только оценкой. |
| `ZeroPrice`, `UnsupportedTerms` | Нулевая полная цена или условия за пределами простой покупки. |
| `Value(ValueError::CurrencyMismatch)` | При создании снимка различаются валюты двух номиналов либо НКД и расчётов. При расчёте полной цены различаются валюты номинала и расчётов. |
| `Value(ValueError::NegativeValue)` | Отрицательный НКД, включая сценарный. Отрицательную котировку заранее отклоняет `NominalPercent::new`. |
| `Value(ValueError::PrecisionLoss)`, `Value(ValueError::Overflow)` | Точный результат требует большей точности или выходит за диапазон `Decimal`. |
