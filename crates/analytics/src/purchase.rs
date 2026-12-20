//! Расчёт покупки целых лотов облигаций по бюджету с НКД, фиксированной комиссией и остатком.

use brokerist_domain::{
    bonds::{BondError, BondQuote},
    values::{Decimal, Lots, Money, Quantity, ValueError},
};

/// Результат расчёта на дату исходной котировки, включая случай без покупки.
/// Все суммы относятся ко всей операции в валюте расчётов.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Purchase<'a> {
    quote: &'a BondQuote,
    budget: Money,
    fixed_fee: Money,
    lots: Lots,
    quantity: Quantity,
    clean_cost: Money,
    accrued_interest: Money,
    commission: Money,
    total: Money,
    remainder: Money,
}

impl<'a> Purchase<'a> {
    /// Снимок с условиями выпуска, режимом, размером лота и датой расчётов.
    pub fn quote(&self) -> &'a BondQuote {
        self.quote
    }

    /// Исходный бюджет до вычета расходов.
    pub fn budget(&self) -> Money {
        self.budget
    }

    /// Заданная плата за исполнение, даже если на покупку не хватило бюджета.
    pub fn fixed_fee(&self) -> Money {
        self.fixed_fee
    }

    /// Число целых лотов. Ноль означает отсутствие покупки.
    pub fn lots(&self) -> Lots {
        self.lots
    }

    /// Количество бумаг в штуках, кратное размеру лота.
    pub fn quantity(&self) -> Quantity {
        self.quantity
    }

    /// Чистая стоимость всех бумаг без НКД и комиссии.
    pub fn clean_cost(&self) -> Money {
        self.clean_cost
    }

    /// Суммарный НКД в составе расходов.
    pub fn accrued_interest(&self) -> Money {
        self.accrued_interest
    }

    /// Учтённая комиссия, равная нулю при отсутствии покупки.
    pub fn commission(&self) -> Money {
        self.commission
    }

    /// Полные затраты с НКД и комиссией.
    pub fn total(&self) -> Money {
        self.total
    }

    /// Неизрасходованная часть бюджета.
    pub fn remainder(&self) -> Money {
        self.remainder
    }
}

/// Выбирает максимум целых лотов по полной цене за бумагу на дату расчётов.
/// Бюджет и фиксированная комиссия за всю покупку заданы в валюте расчётов.
/// Вниз округляется только число лотов. Суммы точны до 18 знаков после точки.
/// Если один лот с комиссией недоступен, сохраняет весь бюджет.
///
/// Возвращает ошибки [BondQuote::purchase_price] даже при нулевом бюджете.
/// [BondError::Value] сообщает об отрицательном бюджете или комиссии,
/// несовпадении валют либо переполнении, включая число бумаг сверх `u64`.
pub fn calculate_purchase(
    quote: &BondQuote,
    budget: Money,
    fixed_fee: Money,
) -> Result<Purchase<'_>, BondError> {
    let price = quote.purchase_price()?;
    if budget.currency != quote.settlement_currency() || fixed_fee.currency != budget.currency {
        return Err(ValueError::CurrencyMismatch.into());
    }
    if budget.amount < Decimal::ZERO || fixed_fee.amount < Decimal::ZERO {
        return Err(ValueError::NegativeValue.into());
    }

    let size = quote.lot_size();
    let lots = if budget.amount > fixed_fee.amount {
        budget.checked_sub(fixed_fee)?.whole_lots(price, size)?
    } else {
        Lots(0)
    };
    let quantity = size.quantity(lots)?;
    let clean_cost = quote.clean_price()?.cost(quantity)?;
    let dirty_cost = price.cost(quantity)?;
    let accrued_interest = dirty_cost.checked_sub(clean_cost)?;
    let commission = if lots == Lots(0) {
        Money {
            amount: Decimal::ZERO,
            currency: budget.currency,
        }
    } else {
        fixed_fee
    };
    let total = dirty_cost.checked_add(commission)?;
    let remainder = budget.checked_sub(total)?;
    Ok(Purchase {
        quote,
        budget,
        fixed_fee,
        lots,
        quantity,
        clean_cost,
        accrued_interest,
        commission,
        total,
        remainder,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use brokerist_domain::{
        bonds::{BondFeatures, BondTerms, CouponType, IssuerCategory, Settlement},
        instruments::{
            AssetKind, Instrument, InstrumentId, IssuerLink, TradingKey, TradingMode, TradingModeId,
        },
        provenance::{
            Moment,
            ObservationValue::{self, *},
            Provenance, SourceId,
        },
        values::{Currency, LotSize, NominalPercent, Unit},
    };

    fn rub(amount: &str) -> Money {
        Money {
            amount: amount.parse().unwrap(),
            currency: Currency::Rub,
        }
    }

    fn quote(size: u64, percent: &str, interest: ObservationValue<Money>) -> BondQuote {
        let date = "2027-01-11".parse().unwrap();
        let source = Provenance {
            source: SourceId::new("demo").unwrap(),
            source_reference: None,
            trading_date: Some(date),
            event_at: None,
            published_at: None,
            received_at: Moment::new(date, 15, 0, 0, 0, 180).unwrap(),
        };
        let bond = Instrument {
            id: InstrumentId::new("B1").unwrap(),
            kind: AssetKind::Bond,
            issuer: IssuerLink::Unknown,
        };
        let features = BondFeatures {
            issuer_category: IssuerCategory::Corporate,
            coupon: CouponType::Fixed,
            indexed_nominal: Some(false),
            amortizing: Some(false),
            has_offer: Some(false),
            substitution: Some(false),
            currency_linked: Some(false),
        };
        let terms = BondTerms::new(&bond, rub("1000"), features, source.clone()).unwrap();
        let mode = TradingMode {
            key: TradingKey {
                instrument: bond.id,
                mode: TradingModeId::new("demo/main").unwrap(),
            },
            ticker: "ORION".into(),
            currency: Currency::Rub,
            lot_size: Some(LotSize::new(size).unwrap()),
        };
        let settlement = Settlement {
            date,
            current_nominal: rub("1000"),
            clean_percent: NominalPercent::new(percent.parse().unwrap()).unwrap(),
            accrued_interest: interest,
            provenance: source,
        };
        BondQuote::new(terms, &mode, settlement).unwrap()
    }

    #[test]
    fn buys_whole_lots_and_charges_interest_and_fee_once() {
        for (size, lots, count, clean, interest, total, remaining) in [
            (1, 10, "10", "9700", "100", "9820", "180"),
            (3, 3, "9", "8730", "90", "8840", "1160"),
        ] {
            let quote = quote(size, "97", Confirmed(rub("10")));
            let result = calculate_purchase(&quote, rub("10000"), rub("20")).unwrap();
            assert_eq!(result.quote(), &quote);
            assert_eq!(result.budget(), rub("10000"));
            assert_eq!(result.lots(), Lots(lots));
            assert_eq!(result.quantity().unit(), Unit::Security);
            assert_eq!(result.quantity().amount(), count.parse().unwrap());
            assert_eq!(result.clean_cost(), rub(clean));
            assert_eq!(result.accrued_interest(), rub(interest));
            assert_eq!(result.commission(), rub("20"));
            assert_eq!(result.total(), rub(total));
            assert_eq!(result.remainder(), rub(remaining));
        }
    }

    #[test]
    fn preserves_entire_budget_until_first_lot_is_affordable() {
        let quote = quote(1, "97", Confirmed(rub("10")));
        for budget in ["0", "19", "20", "999", "999.999999999999999999"] {
            let result = calculate_purchase(&quote, rub(budget), rub("20")).unwrap();
            assert_eq!(result.lots(), Lots(0));
            assert_eq!(result.quantity().amount(), Decimal::ZERO);
            assert_eq!(result.fixed_fee(), rub("20"));
            assert_eq!(result.clean_cost(), rub("0"));
            assert_eq!(result.accrued_interest(), rub("0"));
            assert_eq!(result.commission(), rub("0"));
            assert_eq!(result.total(), rub("0"));
            assert_eq!(result.remainder(), rub(budget));
        }
        let exact = calculate_purchase(&quote, rub("1000"), rub("20")).unwrap();
        assert_eq!(exact.lots(), Lots(1));
        assert_eq!(exact.total(), rub("1000"));
        assert_eq!(exact.remainder(), rub("0"));
    }

    #[test]
    fn preserves_sub_kopeck_amounts_and_floors_only_lots() {
        let quote = quote(2, "97.00001", Confirmed(rub("0.001")));
        let result = calculate_purchase(&quote, rub("3880.0044"), rub("0.0001")).unwrap();
        assert_eq!(result.lots(), Lots(1));
        assert_eq!(result.clean_cost(), rub("1940.0002"));
        assert_eq!(result.accrued_interest(), rub("0.002"));
        assert_eq!(result.total(), rub("1940.0023"));
        assert_eq!(result.remainder(), rub("1940.0021"));
    }

    #[test]
    fn rejects_negative_amounts_and_incompatible_currencies_even_without_a_purchase() {
        let quote = quote(1, "97", Confirmed(rub("10")));
        let usd = Money {
            currency: Currency::Usd,
            ..rub("0")
        };
        for (budget, fee) in [(rub("-1"), rub("0")), (rub("0"), rub("-1"))] {
            assert_eq!(
                calculate_purchase(&quote, budget, fee),
                Err(BondError::Value(ValueError::NegativeValue))
            );
        }
        for (budget, fee) in [(usd, rub("0")), (rub("0"), usd), (usd, usd)] {
            assert_eq!(
                calculate_purchase(&quote, budget, fee),
                Err(BondError::Value(ValueError::CurrencyMismatch))
            );
        }
    }

    #[test]
    fn requires_confirmed_interest_and_positive_purchase_price() {
        for (interest, error) in [
            (Unknown, BondError::UnknownAccruedInterest),
            (Scenario(rub("0")), BondError::ScenarioAccruedInterest),
        ] {
            assert_eq!(
                calculate_purchase(&quote(1, "97", interest), rub("0"), rub("0")),
                Err(error)
            );
        }
        let zero = quote(1, "0", Confirmed(rub("0")));
        assert_eq!(
            calculate_purchase(&zero, rub("0"), rub("0")),
            Err(BondError::ZeroPrice)
        );
        let confirmed = quote(1, "97", Confirmed(rub("0")));
        let result = calculate_purchase(&confirmed, rub("970"), rub("0")).unwrap();
        assert_eq!(result.lots(), Lots(1));
        assert_eq!(result.total(), rub("970"));
    }

    #[test]
    fn reports_quantity_overflow_without_truncating_the_order() {
        let quote = quote(1, "0.1", Confirmed(rub("0")));
        let budget = rub("18446744073709551616");
        assert_eq!(
            calculate_purchase(&quote, budget, rub("0")),
            Err(BondError::Value(ValueError::Overflow))
        );
        let result = calculate_purchase(&quote, budget, rub("1")).unwrap();
        assert_eq!(result.lots(), Lots(u64::MAX));
        assert_eq!(result.remainder(), rub("0"));
    }
}
