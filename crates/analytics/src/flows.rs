//! Поступления за всю позицию до погашения и прибыль за срок до налогов.

use std::{error::Error, fmt};

use brokerist_domain::{
    bonds::CouponType,
    provenance::{Date, ObservationValue::*},
    schedule::{BondEvent, BondSchedule, Entitlement, EventKind, ScheduleError},
    values::{Decimal, Lots, Money, ValueError},
};

use crate::purchase::Purchase;

/// Подтверждение полноты списка событий адаптером. Статус сумм проверяется отдельно.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Coverage {
    /// Известны все даты и виды выплат до погашения.
    Complete,
    /// Возможны пропуски событий.
    Unverified,
}

/// Поступление покупателю по одной строке календаря.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Payment<'a> {
    /// Дата, вид, сумма за бумагу и источник выплаты.
    pub event: &'a BondEvent,
    /// Сумма за все купленные бумаги в валюте расчётов.
    pub amount: Money,
}

/// Точный итог по условиям календаря, если все предусмотренные выплаты состоятся.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Flows<'a> {
    pub purchase: &'a Purchase<'a>,
    pub schedule: &'a BondSchedule,
    /// По возрастанию даты, купон перед погашением в тот же день.
    pub payments: Vec<Payment<'a>>,
    /// Купоны по всей позиции.
    pub coupons: Money,
    /// Возврат основного долга по всей позиции.
    pub principal: Money,
    /// Все поступления, включая возврат долга.
    pub total: Money,
    /// Поступления минус полные затраты на покупку, до налогов. Возможен убыток.
    pub profit: Money,
}

/// Считает выплаты для исполненной покупки простого выпуска с фиксированным купоном.
/// Адаптер подтверждает полноту графика. Право определяется на дату расчётов
/// по [BondSchedule::buyer_payments]. Сохраняется порядок календаря.
/// Суммы в валюте покупки точны до 18 знаков после точки, без округления.
///
/// Возвращает [FlowError] при отсутствии покупки, несовместимом календаре,
/// неподдерживаемых условиях, непроверенном покрытии, неопределённости права
/// или суммы, неполном возврате долга покупателю и ошибке точной арифметики.
pub fn calculate_flows<'a>(
    purchase: &'a Purchase<'a>,
    schedule: &'a BondSchedule,
    coverage: Coverage,
) -> Result<Flows<'a>, FlowError> {
    if purchase.lots() == Lots(0) {
        return Err(FlowError::NoPurchase);
    }
    let events = schedule
        .buyer_payments(purchase.quote())
        .map_err(FlowError::Schedule)?;
    let features = schedule.terms().features();
    if features.coupon != CouponType::Fixed {
        return Err(FlowError::UnsupportedCoupon);
    }
    if features.amortizing != Some(false) {
        return Err(FlowError::UnsupportedAmortization);
    }
    if features.has_offer != Some(false) {
        return Err(FlowError::UnsupportedOffer);
    }
    if coverage != Coverage::Complete {
        return Err(FlowError::UnverifiedCoverage);
    }

    let mut payments = Vec::new();
    let mut coupons = Money {
        amount: Decimal::ZERO,
        currency: purchase.total().currency,
    };
    let mut principal = None;
    for (event, right) in events {
        if right != Entitlement::Eligible {
            return Err(FlowError::UnknownEntitlement(event.date, event.kind));
        }
        let per_security = match event.amount {
            Confirmed(value) => value,
            Unknown => return Err(FlowError::UnknownAmount(event.date, event.kind)),
            Scenario(_) => return Err(FlowError::ScenarioAmount(event.date, event.kind)),
        };
        let amount = per_security.checked_mul(purchase.quantity().amount())?;
        match event.kind {
            EventKind::Coupon => coupons = coupons.checked_add(amount)?,
            EventKind::Redemption => principal = Some(amount),
            EventKind::Amortization => return Err(FlowError::UnsupportedAmortization),
            EventKind::Offer => return Err(FlowError::UnsupportedOffer),
        }
        payments.push(Payment { event, amount });
    }

    // В простом выпуске единственное погашение должно и закрыть долг,
    // и попасть в отбор покупателя. Граница права могла уже пройти.
    if !matches!(schedule.remaining(), Confirmed(m) if m.amount == Decimal::ZERO) {
        return Err(FlowError::IncompleteRedemption);
    }
    let principal = principal.ok_or(FlowError::NoRedemptionRight)?;
    let total = coupons.checked_add(principal)?;
    Ok(Flows {
        purchase,
        schedule,
        payments,
        coupons,
        principal,
        total,
        profit: total.checked_sub(purchase.total())?,
    })
}

/// Причина отсутствия точного итога. Для отдельных событий указаны дата и вид.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FlowError {
    NoPurchase,
    Schedule(ScheduleError),
    UnsupportedCoupon,
    UnsupportedAmortization,
    UnsupportedOffer,
    UnverifiedCoverage,
    UnknownEntitlement(Date, EventKind),
    UnknownAmount(Date, EventKind),
    ScenarioAmount(Date, EventKind),
    IncompleteRedemption,
    NoRedemptionRight,
    Value(ValueError),
}

impl From<ValueError> for FlowError {
    fn from(error: ValueError) -> Self {
        Self::Value(error)
    }
}

impl fmt::Display for FlowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let payment = |kind: &EventKind| match kind {
            EventKind::Coupon => "купона",
            EventKind::Redemption => "погашения",
            EventKind::Amortization => "амортизации",
            EventKind::Offer => "оферты",
        };
        f.write_str(match self {
            Self::NoPurchase => "покупка не состоялась",
            Self::Schedule(error) => return error.fmt(f),
            Self::UnsupportedCoupon => "нужен подтверждённый фиксированный купон",
            Self::UnsupportedAmortization => {
                "нужен выпуск с подтверждённым отсутствием амортизации"
            }
            Self::UnsupportedOffer => "нужен выпуск с подтверждённым отсутствием оферты",
            Self::UnverifiedCoverage => "полнота календаря не подтверждена",
            Self::UnknownEntitlement(date, kind) => {
                return write!(
                    f,
                    "не подтверждено право на получение {} за {date}",
                    payment(kind)
                )
            }
            Self::UnknownAmount(date, kind) => {
                return write!(f, "неизвестна сумма {} за {date}", payment(kind))
            }
            Self::ScenarioAmount(date, kind) => {
                return write!(f, "сумма {} за {date} задана сценарием", payment(kind))
            }
            Self::IncompleteRedemption => "полное погашение долга не подтверждено",
            Self::NoRedemptionRight => "покупателю не причитается погашение",
            Self::Value(error) => return error.fmt(f),
        })
    }
}

impl Error for FlowError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Schedule(error) => Some(error),
            Self::Value(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::purchase::calculate_purchase;
    use brokerist_domain::{
        bonds::{BondFeatures, BondQuote, BondTerms, IssuerCategory, Settlement},
        instruments::{
            AssetKind, Instrument, InstrumentId, IssuerLink, TradingKey, TradingMode, TradingModeId,
        },
        provenance::{Moment, Provenance, SourceId},
        schedule::EventKind::{Coupon, Redemption},
        values::{Currency, LotSize, NominalPercent},
    };

    const FIRST: &str = "2027-07-10";
    const LAST: &str = "2028-01-10";

    fn rub(amount: &str) -> Money {
        Money {
            amount: amount.parse().unwrap(),
            currency: Currency::Rub,
        }
    }

    fn date(s: &str) -> Date {
        s.parse().unwrap()
    }

    fn simple() -> BondFeatures {
        BondFeatures {
            issuer_category: IssuerCategory::Corporate,
            coupon: CouponType::Fixed,
            indexed_nominal: Some(false),
            amortizing: Some(false),
            has_offer: Some(false),
            substitution: Some(false),
            currency_linked: Some(false),
        }
    }

    fn quote(id: &str, size: u64, features: BondFeatures) -> BondQuote {
        let trade = date("2027-01-08");
        let source = Provenance {
            source: SourceId::new("demo").unwrap(),
            source_reference: None,
            trading_date: Some(trade),
            event_at: None,
            published_at: None,
            received_at: Moment::new(trade, 15, 0, 0, 0, 180).unwrap(),
        };
        let bond = Instrument {
            id: InstrumentId::new(id).unwrap(),
            kind: AssetKind::Bond,
            issuer: IssuerLink::Unknown,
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
        BondQuote::new(
            terms,
            &mode,
            Settlement {
                date: date("2027-01-11"),
                current_nominal: rub("1000"),
                clean_percent: NominalPercent::new("97".parse().unwrap()).unwrap(),
                accrued_interest: Confirmed(rub("10")),
                provenance: source,
            },
        )
        .unwrap()
    }

    fn event(q: &BondQuote, day: &str, kind: EventKind, amount: &str) -> BondEvent {
        BondEvent {
            instrument: q.terms().instrument().clone(),
            date: date(day),
            kind,
            amount: Confirmed(rub(amount)),
            last_eligible_settlement: Some(date(day)),
            provenance: q.terms().provenance().clone(),
        }
    }

    fn schedule(q: &BondQuote, events: Vec<BondEvent>) -> BondSchedule {
        BondSchedule::new(q.terms().clone(), events).unwrap()
    }

    fn failure(q: &BondQuote, events: Vec<BondEvent>) -> FlowError {
        let purchase = calculate_purchase(q, rub("10000"), rub("20")).unwrap();
        calculate_flows(&purchase, &schedule(q, events), Coverage::Complete).unwrap_err()
    }

    #[test]
    fn separates_coupons_and_redemption_and_deducts_full_cost_once() {
        let q = quote("B1", 1, simple());
        let purchase = calculate_purchase(&q, rub("10000"), rub("20")).unwrap();
        let calendar = schedule(
            &q,
            vec![
                event(&q, LAST, Redemption, "1000"),
                event(&q, FIRST, Coupon, "50"),
                event(&q, "2027-01-10", Coupon, "50"),
                event(&q, LAST, Coupon, "50"),
            ],
        );
        let flows = calculate_flows(&purchase, &calendar, Coverage::Complete).unwrap();
        assert_eq!(flows.purchase.total(), rub("9820"));
        let rows: Vec<_> = flows
            .payments
            .iter()
            .map(|p| (p.event.date, p.event.kind, p.amount))
            .collect();
        assert_eq!(
            rows,
            [
                (date(FIRST), Coupon, rub("500")),
                (date(LAST), Coupon, rub("500")),
                (date(LAST), Redemption, rub("10000")),
            ]
        );
        assert_eq!(flows.coupons, rub("1000"));
        assert_eq!(flows.principal, rub("10000"));
        assert_eq!(flows.total, rub("11000"));
        assert_eq!(flows.profit, rub("1180"));
    }

    #[test]
    fn uses_settlement_rights_and_security_count_and_preserves_a_loss() {
        let q = quote("B1", 3, simple());
        let purchase = calculate_purchase(&q, rub("3100"), rub("100")).unwrap();
        let mut expired = event(&q, FIRST, Coupon, "50");
        expired.last_eligible_settlement = Some(date("2027-01-10"));
        expired.amount = Unknown;
        let calendar = schedule(
            &q,
            vec![
                event(&q, "2027-01-11", Coupon, "0"),
                expired,
                event(&q, LAST, Coupon, "0.000000000000000001"),
                event(&q, LAST, Redemption, "1000"),
            ],
        );
        let flows = calculate_flows(&purchase, &calendar, Coverage::Complete).unwrap();
        assert_eq!(flows.payments.len(), 3);
        assert_eq!(flows.payments[0].amount, rub("0"));
        assert_eq!(flows.coupons, rub("0.000000000000000003"));
        assert_eq!(flows.principal, rub("3000"));
        assert_eq!(flows.profit, rub("-39.999999999999999997"));
    }

    #[test]
    fn rejects_no_purchase_other_issue_and_unverified_coverage() {
        let q = quote("B1", 1, simple());
        let calendar = schedule(&q, vec![event(&q, LAST, Redemption, "1000")]);
        let skipped = calculate_purchase(&q, rub("999"), rub("20")).unwrap();
        assert_eq!(
            calculate_flows(&skipped, &calendar, Coverage::Complete),
            Err(FlowError::NoPurchase)
        );
        let purchase = calculate_purchase(&q, rub("10000"), rub("20")).unwrap();
        assert_eq!(
            calculate_flows(&purchase, &calendar, Coverage::Unverified),
            Err(FlowError::UnverifiedCoverage)
        );
        let other = quote("B2", 1, simple());
        assert_eq!(
            calculate_flows(&purchase, &schedule(&other, vec![]), Coverage::Complete),
            Err(FlowError::Schedule(ScheduleError::InstrumentMismatch))
        );
    }

    #[test]
    fn distinguishes_unknown_right_missing_amount_and_scenario_for_both_kinds() {
        let q = quote("B1", 1, simple());
        for kind in [Coupon, Redemption] {
            let mut item = event(&q, LAST, kind, "50");
            item.last_eligible_settlement = None;
            assert_eq!(
                failure(&q, vec![item.clone()]),
                FlowError::UnknownEntitlement(date(LAST), kind)
            );
            item.last_eligible_settlement = Some(date(LAST));
            item.amount = Unknown;
            assert_eq!(
                failure(&q, vec![item.clone()]),
                FlowError::UnknownAmount(date(LAST), kind)
            );
            item.amount = Scenario(rub("0"));
            assert_eq!(
                failure(&q, vec![item]),
                FlowError::ScenarioAmount(date(LAST), kind)
            );
        }
    }

    #[test]
    fn requires_full_redemption_payable_to_this_buyer() {
        let q = quote("B1", 1, simple());
        assert_eq!(failure(&q, vec![]), FlowError::IncompleteRedemption);
        assert_eq!(
            failure(
                &q,
                vec![event(&q, LAST, Redemption, "999.999999999999999999")]
            ),
            FlowError::IncompleteRedemption
        );
        let mut expired = event(&q, LAST, Redemption, "1000");
        expired.last_eligible_settlement = Some(date("2027-01-10"));
        assert_eq!(failure(&q, vec![expired]), FlowError::NoRedemptionRight);
    }

    #[test]
    fn refuses_unsupported_or_unverified_features_even_with_known_amounts() {
        for (features, error) in [
            (
                BondFeatures {
                    coupon: CouponType::Floating,
                    ..simple()
                },
                FlowError::UnsupportedCoupon,
            ),
            (
                BondFeatures {
                    coupon: CouponType::Unknown,
                    ..simple()
                },
                FlowError::UnsupportedCoupon,
            ),
            (
                BondFeatures {
                    amortizing: Some(true),
                    ..simple()
                },
                FlowError::UnsupportedAmortization,
            ),
            (
                BondFeatures {
                    amortizing: None,
                    ..simple()
                },
                FlowError::UnsupportedAmortization,
            ),
            (
                BondFeatures {
                    has_offer: Some(true),
                    ..simple()
                },
                FlowError::UnsupportedOffer,
            ),
            (
                BondFeatures {
                    has_offer: None,
                    ..simple()
                },
                FlowError::UnsupportedOffer,
            ),
        ] {
            let q = quote("B1", 1, features);
            assert_eq!(
                failure(
                    &q,
                    vec![
                        event(&q, LAST, Coupon, "50"),
                        event(&q, LAST, Redemption, "1000")
                    ]
                ),
                error
            );
        }
    }

    #[test]
    fn reports_overflow_in_one_payment_or_the_total() {
        let q = quote("B1", 1, simple());
        for amount in ["18000000000000000000", "17014118346046923173"] {
            assert_eq!(
                failure(
                    &q,
                    vec![
                        event(&q, LAST, Coupon, amount),
                        event(&q, LAST, Redemption, "1000")
                    ]
                ),
                FlowError::Value(ValueError::Overflow)
            );
        }
    }
}
