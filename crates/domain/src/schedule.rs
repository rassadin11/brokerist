//! Календарь одного выпуска от начального номинала до последнего события.
//! Суммы в валюте номинала за одну бумагу, без округления и конвертации.

use std::{error::Error, fmt};

use crate::{
    bonds::{BondFeatures, BondQuote, BondTerms, CouponType},
    instruments::InstrumentId,
    provenance::{Date, ObservationValue, ObservationValue::*, Provenance},
    values::{Currency, Decimal, Money, ValueError},
};

/// Виды событий в порядке отображения внутри дня.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum EventKind {
    Coupon,
    Amortization,
    Redemption,
    Offer,
}

/// Условие выплаты из одного снимка календаря. Проверяется в [BondSchedule::new].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BondEvent {
    /// Выпуск из каталога.
    pub instrument: InstrumentId,
    /// Дата выплаты или оферты в календаре источника.
    pub date: Date,
    pub kind: EventKind,
    /// Сумма за бумагу. Для оферты это условная цена выкупа в деньгах.
    pub amount: ObservationValue<Money>,
    /// Последняя дата расчётов, дающая право на выплату, включительно.
    /// При отсутствии подтверждённого правила передают None.
    pub last_eligible_settlement: Option<Date>,
    pub provenance: Provenance,
}

/// Право на выплату при удержании бумаги до погашения.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Entitlement {
    Eligible,
    Ineligible,
    Unknown,
}

impl BondEvent {
    /// Исключает оферты и прошлые выплаты. В день выплаты и раньше
    /// использует подтверждённую границу расчётов или возвращает неизвестное право.
    pub fn entitlement(&self, settlement: Date) -> Entitlement {
        if self.kind == EventKind::Offer || self.date < settlement {
            return Entitlement::Ineligible;
        }
        match self.last_eligible_settlement {
            Some(last) if settlement <= last => Entitlement::Eligible,
            Some(_) => Entitlement::Ineligible,
            None => Entitlement::Unknown,
        }
    }

    fn validate(&self, features: BondFeatures, currency: Currency) -> Result<(), ScheduleError> {
        if let Confirmed(amount) | Scenario(amount) = self.amount {
            if amount.currency != currency {
                return Err(ScheduleError::Value(ValueError::CurrencyMismatch));
            }
            if amount.amount < Decimal::ZERO {
                return Err(ScheduleError::Value(ValueError::NegativeValue));
            }
        }
        if self
            .last_eligible_settlement
            .is_some_and(|last| last > self.date || self.kind == EventKind::Offer)
        {
            return Err(ScheduleError::InvalidCutoff);
        }
        match self.kind {
            EventKind::Coupon if features.coupon == CouponType::ZeroCoupon => {
                Err(ScheduleError::ContradictoryTerms)
            }
            EventKind::Offer if features.has_offer == Some(false) => {
                Err(ScheduleError::ContradictoryTerms)
            }
            EventKind::Amortization if features.amortizing == Some(false) => {
                Err(ScheduleError::ContradictoryTerms)
            }
            _ => Ok(()),
        }
    }
}

/// Событие и остаток номинала сразу после него, за одну бумагу.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScheduleEntry {
    pub event: BondEvent,
    pub remaining: ObservationValue<Money>,
}

/// Проверенный график без индексации. Может содержать неполное погашение.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BondSchedule {
    terms: BondTerms,
    entries: Vec<ScheduleEntry>,
}

impl BondSchedule {
    /// Строит календарь в порядке дат и [EventKind] из событий в любом порядке.
    /// Нужна вся история возвратов с выпуска. Суммы точны до 18 знаков после точки.
    ///
    /// Отклоняет неподтверждённое отсутствие индексации, чужой выпуск, смесь
    /// источников событий, противоречия условиям, даты права после выплаты,
    /// право на оферту, отрицательные суммы, другие валюты, повтор вида в день,
    /// события после погашения и возврат сверх доступного остатка.
    pub fn new(terms: BondTerms, mut events: Vec<BondEvent>) -> Result<Self, ScheduleError> {
        if terms.features().indexed_nominal != Some(false) {
            return Err(ScheduleError::UnsupportedIndexation);
        }
        if let Some(first) = events.first() {
            if events
                .iter()
                .any(|e| e.provenance.source != first.provenance.source)
            {
                return Err(ScheduleError::MixedSources);
            }
        }
        events.sort_unstable_by_key(|event| (event.date, event.kind));
        if events
            .windows(2)
            .any(|pair| pair[0].date == pair[1].date && pair[0].kind == pair[1].kind)
        {
            return Err(ScheduleError::DuplicateEvent);
        }

        let mut entries = Vec::with_capacity(events.len());
        // После пропуска вычитаем известные платежи из верхней границы,
        // но не выдаём её за рассчитанный остаток.
        let mut limit = terms.initial_nominal();
        let mut remaining = Confirmed(limit);
        let mut redeemed = false;
        for event in events {
            if &event.instrument != terms.instrument() {
                return Err(ScheduleError::InstrumentMismatch);
            }
            event.validate(terms.features(), limit.currency)?;
            if redeemed {
                return Err(ScheduleError::AfterRedemption);
            }
            if matches!(event.kind, EventKind::Amortization | EventKind::Redemption) {
                if let Confirmed(amount) | Scenario(amount) = event.amount {
                    limit = limit.checked_sub(amount).map_err(ScheduleError::Value)?;
                    if limit.amount < Decimal::ZERO {
                        return Err(ScheduleError::ExcessPrincipal);
                    }
                }
                remaining = match (remaining, event.amount) {
                    (Unknown, _) | (_, Unknown) => Unknown,
                    (Scenario(_), _) | (_, Scenario(_)) => Scenario(limit),
                    _ => Confirmed(limit),
                };
                redeemed = event.kind == EventKind::Redemption || limit.amount == Decimal::ZERO;
            }
            entries.push(ScheduleEntry { event, remaining });
        }
        Ok(Self { terms, entries })
    }

    /// Исходные условия, включая идентификатор выпуска и начальный номинал.
    pub fn terms(&self) -> &BondTerms {
        &self.terms
    }

    /// Все события по возрастанию даты и вида, включая оферты и пропуски сумм.
    pub fn entries(&self) -> &[ScheduleEntry] {
        &self.entries
    }

    /// Остаток за бумагу до всех событий указанной календарной даты.
    pub fn remaining_before(&self, date: Date) -> ObservationValue<Money> {
        let end = self
            .entries
            .partition_point(|entry| entry.event.date < date);
        self.balance_after(&self.entries[..end])
    }

    /// Остаток за бумагу после всех событий. Для пустого графика равен начальному номиналу.
    pub fn remaining(&self) -> ObservationValue<Money> {
        self.balance_after(&self.entries)
    }

    fn balance_after(&self, entries: &[ScheduleEntry]) -> ObservationValue<Money> {
        entries
            .last()
            .map_or(Confirmed(self.terms.initial_nominal()), |entry| {
                entry.remaining
            })
    }

    /// Возвращает выплаты с правом [Entitlement::Eligible] или [Entitlement::Unknown]
    /// в порядке календаря. Для точного итога требуется подтверждение и права, и суммы.
    ///
    /// Отклоняет другой выпуск, расхождение условий или начального номинала
    /// и отсутствие подтверждённого совпадения остатка на начало даты расчётов.
    pub fn buyer_payments(
        &self,
        quote: &BondQuote,
    ) -> Result<impl Iterator<Item = (&BondEvent, Entitlement)>, ScheduleError> {
        if self.terms.instrument() != quote.terms().instrument() {
            return Err(ScheduleError::InstrumentMismatch);
        }
        if self.terms.initial_nominal() != quote.terms().initial_nominal()
            || self.terms.features() != quote.terms().features()
        {
            return Err(ScheduleError::ContradictoryTerms);
        }
        let date = quote.settlement().date;
        if self.remaining_before(date) != Confirmed(quote.settlement().current_nominal) {
            return Err(ScheduleError::UnverifiedNominal);
        }
        Ok(self.entries.iter().filter_map(move |entry| {
            let right = entry.event.entitlement(date);
            (right != Entitlement::Ineligible).then_some((&entry.event, right))
        }))
    }
}

/// Причина отказа в построении календаря или его сопоставлении с котировкой.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScheduleError {
    UnsupportedIndexation,
    InstrumentMismatch,
    MixedSources,
    ContradictoryTerms,
    InvalidCutoff,
    DuplicateEvent,
    AfterRedemption,
    ExcessPrincipal,
    UnverifiedNominal,
    Value(ValueError),
}

impl fmt::Display for ScheduleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnsupportedIndexation => "не подтверждено отсутствие индексации номинала",
            Self::InstrumentMismatch => "другой выпуск облигации",
            Self::MixedSources => "в календаре смешаны источники событий",
            Self::ContradictoryTerms => "противоречие условиям выпуска",
            Self::InvalidCutoff => "недопустимая граница права на выплату",
            Self::DuplicateEvent => "повтор вида события за одну дату",
            Self::AfterRedemption => "событие после погашения",
            Self::ExcessPrincipal => "возврат долга превышает остаток номинала",
            Self::UnverifiedNominal => "остаток на начало даты расчётов не подтверждён календарём",
            Self::Value(error) => return error.fmt(f),
        })
    }
}

impl Error for ScheduleError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Value(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::EventKind::*;
    use super::*;
    use crate::{
        bonds::{IssuerCategory, Settlement},
        instruments::{AssetKind, Instrument, IssuerLink, TradingKey, TradingMode, TradingModeId},
        provenance::{Moment, SourceId},
        values::{LotSize, NominalPercent},
    };

    fn rub(amount: &str) -> Money {
        Money {
            amount: amount.parse().unwrap(),
            currency: Currency::Rub,
        }
    }

    fn day(day: u8) -> Date {
        Date::new(2027, 1, day).unwrap()
    }

    fn source() -> Provenance {
        Provenance {
            source: SourceId::new("demo").unwrap(),
            source_reference: Some("demo/B1".into()),
            trading_date: Some(day(8)),
            event_at: None,
            published_at: None,
            received_at: Moment::new(day(8), 15, 0, 0, 0, 180).unwrap(),
        }
    }

    fn features() -> BondFeatures {
        BondFeatures {
            issuer_category: IssuerCategory::Corporate,
            coupon: CouponType::Variable,
            indexed_nominal: Some(false),
            amortizing: Some(true),
            has_offer: Some(true),
            substitution: Some(false),
            currency_linked: Some(false),
        }
    }

    fn terms(id: &str, features: BondFeatures) -> BondTerms {
        let bond = Instrument {
            id: InstrumentId::new(id).unwrap(),
            kind: AssetKind::Bond,
            issuer: IssuerLink::Unknown,
        };
        BondTerms::new(&bond, rub("1000"), features, source()).unwrap()
    }

    fn quote(id: &str, nominal: &str) -> BondQuote {
        let terms = terms(id, features());
        let mode = TradingMode {
            key: TradingKey {
                instrument: terms.instrument().clone(),
                mode: TradingModeId::new("main").unwrap(),
            },
            ticker: "ORION".into(),
            currency: Currency::Rub,
            lot_size: Some(LotSize::new(3).unwrap()),
        };
        let settlement = Settlement {
            date: day(11),
            current_nominal: rub(nominal),
            clean_percent: NominalPercent::new("97".parse().unwrap()).unwrap(),
            accrued_interest: Confirmed(rub("10")),
            provenance: source(),
        };
        BondQuote::new(terms, &mode, settlement).unwrap()
    }

    fn event(date: u8, kind: EventKind, amount: ObservationValue<Money>) -> BondEvent {
        BondEvent {
            instrument: InstrumentId::new("B1").unwrap(),
            date: day(date),
            kind,
            amount,
            last_eligible_settlement: (kind != Offer).then_some(day(date)),
            provenance: source(),
        }
    }

    fn schedule(events: Vec<BondEvent>) -> Result<BondSchedule, ScheduleError> {
        BondSchedule::new(terms("B1", features()), events)
    }

    #[test]
    fn separates_same_day_coupon_principal_and_conditional_offer() {
        let calendar = schedule(vec![
            event(24, Redemption, Confirmed(rub("800"))),
            event(10, Amortization, Confirmed(rub("200"))),
            event(16, Offer, Confirmed(rub("800"))),
            event(24, Coupon, Confirmed(rub("32"))),
            event(10, Coupon, Confirmed(rub("40"))),
        ])
        .unwrap();
        let rows = calendar.entries();
        assert_eq!(rows[0].event.kind, Coupon);
        assert_eq!(rows[0].remaining, Confirmed(rub("1000")));
        assert_eq!(rows[1].remaining, Confirmed(rub("800")));
        assert_eq!(rows[2].event.kind, Offer);
        assert_eq!(rows[2].remaining, Confirmed(rub("800")));
        assert_eq!(rows[3].remaining, Confirmed(rub("800")));
        assert_eq!(calendar.remaining_before(day(10)), Confirmed(rub("1000")));
        assert_eq!(calendar.remaining_before(day(11)), Confirmed(rub("800")));
        assert_eq!(calendar.remaining(), Confirmed(rub("0")));
        assert_eq!(
            calendar
                .buyer_payments(&quote("B1", "800"))
                .unwrap()
                .map(|(e, right)| (e.kind, e.amount, right))
                .collect::<Vec<_>>(),
            [
                (Coupon, Confirmed(rub("32")), Entitlement::Eligible),
                (Redemption, Confirmed(rub("800")), Entitlement::Eligible),
            ]
        );
    }

    #[test]
    fn applies_inclusive_cutoff_independently_of_payment_amount() {
        let mut no_right = event(12, Coupon, Confirmed(rub("41")));
        no_right.last_eligible_settlement = Some(day(10));
        let mut unknown = event(11, Amortization, Confirmed(rub("200")));
        unknown.last_eligible_settlement = None;
        let mut future = event(13, Coupon, Unknown);
        future.last_eligible_settlement = None;
        let calendar = schedule(vec![
            event(9, Coupon, Unknown),
            event(11, Coupon, Confirmed(rub("0"))),
            unknown,
            no_right,
            future,
            event(14, Coupon, Unknown),
            event(15, Coupon, Scenario(rub("40"))),
        ])
        .unwrap();
        let payments = calendar
            .buyer_payments(&quote("B1", "1000"))
            .unwrap()
            .map(|(e, right)| (e.date, e.amount, right))
            .collect::<Vec<_>>();
        assert_eq!(
            payments,
            [
                (day(11), Confirmed(rub("0")), Entitlement::Eligible),
                (day(11), Confirmed(rub("200")), Entitlement::Unknown),
                (day(13), Unknown, Entitlement::Unknown),
                (day(14), Unknown, Entitlement::Eligible),
                (day(15), Scenario(rub("40")), Entitlement::Eligible),
            ]
        );
        assert_eq!(calendar.remaining(), Confirmed(rub("800")));
    }

    #[test]
    fn propagates_scenario_and_missing_principal_without_rounding() {
        let calendar = schedule(vec![
            event(8, Amortization, Scenario(rub("0.000000000000000001"))),
            event(9, Amortization, Confirmed(rub("200"))),
            event(10, Amortization, Unknown),
            event(12, Redemption, Confirmed(rub("700"))),
        ])
        .unwrap();
        assert_eq!(
            calendar.remaining_before(day(10)),
            Scenario(rub("799.999999999999999999"))
        );
        assert_eq!(calendar.remaining(), Unknown);
        assert_eq!(
            calendar.buyer_payments(&quote("B1", "800")).err(),
            Some(ScheduleError::UnverifiedNominal)
        );
    }

    #[test]
    fn rejects_duplicates_and_excess_returns_even_after_missing_amount() {
        let first = event(10, Amortization, Confirmed(rub("200")));
        for duplicate in [first.clone(), event(10, Amortization, Unknown)] {
            assert_eq!(
                schedule(vec![first.clone(), duplicate]),
                Err(ScheduleError::DuplicateEvent)
            );
        }
        for excess in [
            Confirmed(rub("900")),
            Scenario(rub("800.000000000000000001")),
        ] {
            let last = event(20, Redemption, excess);
            assert_eq!(
                schedule(vec![first.clone(), last.clone()]),
                Err(ScheduleError::ExcessPrincipal)
            );
            assert_eq!(
                schedule(vec![first.clone(), event(12, Amortization, Unknown), last]),
                Err(ScheduleError::ExcessPrincipal)
            );
        }
    }

    #[test]
    fn retains_unpaid_balance_and_rejects_events_after_redemption() {
        let last = event(20, Redemption, Confirmed(rub("700")));
        assert_eq!(
            schedule(vec![]).unwrap().remaining(),
            Confirmed(rub("1000"))
        );
        assert_eq!(
            schedule(vec![last.clone()]).unwrap().remaining(),
            Confirmed(rub("300"))
        );
        assert_eq!(
            schedule(vec![last, event(21, Coupon, Unknown)]),
            Err(ScheduleError::AfterRedemption)
        );
    }

    #[test]
    fn checks_issue_terms_and_opening_balance() {
        let calendar = schedule(vec![]).unwrap();
        assert_eq!(
            calendar.buyer_payments(&quote("B2", "1000")).err(),
            Some(ScheduleError::InstrumentMismatch)
        );
        assert_eq!(
            calendar.buyer_payments(&quote("B1", "800")).err(),
            Some(ScheduleError::UnverifiedNominal)
        );
        let mut data = features();
        data.indexed_nominal = None;
        assert_eq!(
            BondSchedule::new(terms("B1", data), vec![]),
            Err(ScheduleError::UnsupportedIndexation)
        );
        data = features();
        data.amortizing = Some(false);
        assert_eq!(
            BondSchedule::new(terms("B1", data), vec![event(10, Amortization, Unknown)]),
            Err(ScheduleError::ContradictoryTerms)
        );
    }

    #[test]
    fn rejects_invalid_money_cutoff_source_and_instrument() {
        for amount in [Confirmed(rub("-1")), Scenario(rub("-0.01"))] {
            assert_eq!(
                schedule(vec![event(12, Coupon, amount)]),
                Err(ScheduleError::Value(ValueError::NegativeValue))
            );
        }
        let usd = Money {
            currency: Currency::Usd,
            ..rub("10")
        };
        assert_eq!(
            schedule(vec![event(12, Redemption, Scenario(usd))]),
            Err(ScheduleError::Value(ValueError::CurrencyMismatch))
        );
        let mut bad = event(9, Coupon, Unknown);
        bad.last_eligible_settlement = Some(day(10));
        assert_eq!(schedule(vec![bad]), Err(ScheduleError::InvalidCutoff));
        let mut other = event(10, Coupon, Unknown);
        other.provenance.source = SourceId::new("other").unwrap();
        assert_eq!(
            schedule(vec![event(9, Coupon, Unknown), other.clone()]),
            Err(ScheduleError::MixedSources)
        );
        other.instrument = InstrumentId::new("B2").unwrap();
        assert_eq!(
            schedule(vec![other]),
            Err(ScheduleError::InstrumentMismatch)
        );
    }
}
