//! Условия выпуска и стоимость одной облигации на дату расчётов.
//!
//! Номиналы и НКД даны за одну бумагу. Котировка в процентах относится
//! к текущему номиналу. Все операции точные, без округления и конвертации.

use std::{error::Error, fmt};

use crate::{
    instruments::{AssetKind, Instrument, InstrumentId, TradingMode, TradingModeId},
    provenance::{Date, ObservationValue, Provenance},
    values::{Currency, Decimal, LotSize, Money, NominalPercent, Unit, UnitPrice, ValueError},
};

/// Категория эмитента. Связь с юридическим лицом хранит каталог.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IssuerCategory {
    Federal,
    Regional,
    Municipal,
    Corporate,
    Other,
    Unknown,
}

/// Механизм купона. Известность размера каждой выплаты определяет календарь.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CouponType {
    ZeroCoupon,
    Fixed,
    Variable,
    Floating,
    Other,
    Unknown,
}

/// Независимые условия выпуска. Для признаков `None` означает отсутствие сведений.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BondFeatures {
    pub issuer_category: IssuerCategory,
    pub coupon: CouponType,
    pub indexed_nominal: Option<bool>,
    pub amortizing: Option<bool>,
    pub has_offer: Option<bool>,
    pub substitution: Option<bool>,
    pub currency_linked: Option<bool>,
}

/// Условия одного выпуска по данным источника.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BondTerms {
    instrument: InstrumentId,
    initial_nominal: Money,
    features: BondFeatures,
    provenance: Provenance,
}

impl BondTerms {
    /// Принимает запись выпуска, начальный номинал за бумагу, условия и источник.
    /// Возвращает [BondError::NotBond] для другого типа актива или
    /// [BondError::InvalidNominal] при неположительном начальном номинале.
    pub fn new(
        instrument: &Instrument,
        initial_nominal: Money,
        features: BondFeatures,
        provenance: Provenance,
    ) -> Result<Self, BondError> {
        if instrument.kind != AssetKind::Bond {
            return Err(BondError::NotBond);
        }
        if initial_nominal.amount <= Decimal::ZERO {
            return Err(BondError::InvalidNominal);
        }
        Ok(Self {
            instrument: instrument.id.clone(),
            initial_nominal,
            features,
            provenance,
        })
    }

    /// Идентификатор выпуска в каталоге.
    pub fn instrument(&self) -> &InstrumentId {
        &self.instrument
    }

    /// Начальная сумма долга за бумагу в валюте номинала.
    pub fn initial_nominal(&self) -> Money {
        self.initial_nominal
    }

    /// Совокупность признаков выпуска из источника.
    pub fn features(&self) -> BondFeatures {
        self.features
    }

    /// Источник и время получения условий выпуска.
    pub fn provenance(&self) -> &Provenance {
        &self.provenance
    }
}

/// Снимок для одного режима и одной даты расчётов. Дату применимости всех
/// компонентов подтверждает вызывающий код до создания [BondQuote].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Settlement {
    /// Календарная дата расчётов по сделке.
    pub date: Date,
    /// Подтверждённый остаток номинала на одну бумагу.
    pub current_nominal: Money,
    /// Чистая котировка в процентах от текущего номинала.
    pub clean_percent: NominalPercent,
    /// НКД за одну бумагу в валюте расчётов.
    pub accrued_interest: ObservationValue<Money>,
    /// Происхождение снимка, включая отдельную торговую дату, если она известна.
    pub provenance: Provenance,
}

/// Котировка на дату расчётов в одном режиме конкретного выпуска.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BondQuote {
    terms: BondTerms,
    mode: TradingModeId,
    settlement_currency: Currency,
    lot_size: LotSize,
    settlement: Settlement,
}

impl BondQuote {
    /// Связывает условия, режим торгов и снимок. Допускает различие валют
    /// номинала и расчётов для хранения котировки.
    ///
    /// Отклоняет чужой выпуск, отсутствие лота, неположительный текущий
    /// номинал, отличие его валюты от начальной, а также отрицательный
    /// НКД или НКД в валюте, отличной от валюты расчётов режима.
    pub fn new(
        terms: BondTerms,
        mode: &TradingMode,
        settlement: Settlement,
    ) -> Result<Self, BondError> {
        if terms.instrument != mode.key.instrument {
            return Err(BondError::InstrumentMismatch);
        }
        let lot_size = mode.lot_size.ok_or(BondError::MissingLotSize)?;
        if settlement.current_nominal.amount <= Decimal::ZERO {
            return Err(BondError::InvalidNominal);
        }
        if settlement.current_nominal.currency != terms.initial_nominal.currency {
            return Err(ValueError::CurrencyMismatch.into());
        }
        if let ObservationValue::Confirmed(accrued) | ObservationValue::Scenario(accrued) =
            settlement.accrued_interest
        {
            if accrued.currency != mode.currency {
                return Err(ValueError::CurrencyMismatch.into());
            }
            if accrued.amount < Decimal::ZERO {
                return Err(ValueError::NegativeValue.into());
            }
        }
        Ok(Self {
            terms,
            mode: mode.key.mode.clone(),
            settlement_currency: mode.currency,
            lot_size,
            settlement,
        })
    }

    /// Условия и идентификатор выпуска.
    pub fn terms(&self) -> &BondTerms {
        &self.terms
    }

    /// Идентификатор торгового режима котировки.
    pub fn mode(&self) -> &TradingModeId {
        &self.mode
    }

    /// Валюта расчётов по сделке в выбранном режиме.
    pub fn settlement_currency(&self) -> Currency {
        self.settlement_currency
    }

    /// Число бумаг в одном лоте по снимку режима.
    pub fn lot_size(&self) -> LotSize {
        self.lot_size
    }

    /// Исходные параметры цены с датой расчётов и статусом НКД.
    pub fn settlement(&self) -> &Settlement {
        &self.settlement
    }

    /// Чистая цена за бумагу в валюте номинала, даже при неизвестном НКД.
    /// Точное произведение текущего номинала на процент, делённое на 100.
    /// Ошибка при переполнении или потере точности.
    pub fn clean_price(&self) -> Result<UnitPrice, BondError> {
        Ok(self
            .settlement
            .clean_percent
            .price(self.settlement.current_nominal)?)
    }

    /// Чистая цена плюс НКД за бумагу без комиссии и округления.
    /// Дополнительно к ошибкам [Self::clean_price] отклоняет несовместимые
    /// валюты, неизвестный и сценарный НКД, переполнение при сложении.
    pub fn dirty_price(&self) -> Result<UnitPrice, BondError> {
        if self.settlement.current_nominal.currency != self.settlement_currency {
            return Err(ValueError::CurrencyMismatch.into());
        }
        let accrued = match self.settlement.accrued_interest {
            ObservationValue::Confirmed(amount) => amount,
            ObservationValue::Unknown => return Err(BondError::UnknownAccruedInterest),
            ObservationValue::Scenario(_) => return Err(BondError::ScenarioAccruedInterest),
        };
        let total = self.clean_price()?.money().checked_add(accrued)?;
        Ok(UnitPrice::new(total, Unit::Security)?)
    }

    /// Цена с НКД за бумагу для покупки целых лотов в простой модели.
    /// Кроме ошибок [Self::dirty_price] отклоняет нулевую полную цену
    /// и выпуски без подтверждённого отсутствия индексации, замещения
    /// и валютной привязки. Прогноз будущих купонов не требуется.
    pub fn purchase_price(&self) -> Result<UnitPrice, BondError> {
        let price = self.dirty_price()?;
        if price.money().amount == Decimal::ZERO {
            return Err(BondError::ZeroPrice);
        }
        let features = self.terms.features;
        if features.indexed_nominal != Some(false)
            || features.substitution != Some(false)
            || features.currency_linked != Some(false)
        {
            return Err(BondError::UnsupportedTerms);
        }
        Ok(price)
    }
}

/// Причина отказа в создании снимка или точном расчёте цены.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BondError {
    NotBond,
    InvalidNominal,
    InstrumentMismatch,
    MissingLotSize,
    UnknownAccruedInterest,
    ScenarioAccruedInterest,
    ZeroPrice,
    UnsupportedTerms,
    Value(ValueError),
}

impl From<ValueError> for BondError {
    fn from(error: ValueError) -> Self {
        Self::Value(error)
    }
}

impl fmt::Display for BondError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NotBond => "инструмент не является облигацией",
            Self::InvalidNominal => "для котировки требуется положительный номинал",
            Self::InstrumentMismatch => "торговый режим относится к другому выпуску",
            Self::MissingLotSize => "не указан размер лота облигации",
            Self::UnknownAccruedInterest => "НКД неизвестен",
            Self::ScenarioAccruedInterest => "НКД задан сценарием",
            Self::ZeroPrice => "цена покупки с НКД равна нулю",
            Self::UnsupportedTerms => "условия выпуска вне простой модели покупки",
            Self::Value(error) => return error.fmt(formatter),
        })
    }
}

impl Error for BondError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Value(error) => Some(error),
            _ => None,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        instruments::{IssuerLink, TradingKey},
        provenance::{Moment, ObservationValue::*, SourceId},
    };

    fn rub(amount: &str) -> Money {
        Money {
            amount: amount.parse().unwrap(),
            currency: Currency::Rub,
        }
    }

    fn source(id: &str) -> Provenance {
        let date = "2027-01-08".parse().unwrap();
        Provenance {
            source: SourceId::new(id).unwrap(),
            source_reference: None,
            trading_date: Some(date),
            event_at: None,
            published_at: None,
            received_at: Moment::new(date, 15, 0, 0, 0, 180).unwrap(),
        }
    }

    fn sample() -> (BondTerms, TradingMode, Settlement) {
        let instrument = Instrument {
            id: InstrumentId::new("B1").unwrap(),
            kind: AssetKind::Bond,
            issuer: IssuerLink::Unknown,
        };
        let features = BondFeatures {
            issuer_category: IssuerCategory::Corporate,
            coupon: CouponType::Variable,
            indexed_nominal: Some(false),
            amortizing: Some(true),
            has_offer: Some(true),
            substitution: Some(false),
            currency_linked: Some(false),
        };
        let terms = BondTerms::new(&instrument, rub("1000"), features, source("registry")).unwrap();
        let mode = TradingMode {
            key: TradingKey {
                instrument: instrument.id,
                mode: TradingModeId::new("demo/main").unwrap(),
            },
            ticker: "ORION".to_string(),
            currency: Currency::Rub,
            lot_size: Some(LotSize::new(3).unwrap()),
        };
        let settlement = Settlement {
            date: "2027-01-11".parse().unwrap(),
            current_nominal: rub("800"),
            clean_percent: NominalPercent::new("97".parse().unwrap()).unwrap(),
            accrued_interest: Confirmed(rub("10")),
            provenance: source("venue"),
        };
        (terms, mode, settlement)
    }

    #[test]
    fn prices_amortizing_variable_coupon_bond_per_security() {
        let (terms, mode, data) = sample();
        let quote = BondQuote::new(terms, &mode, data).unwrap();
        assert_eq!(quote.terms().instrument(), &mode.key.instrument);
        assert_eq!(quote.terms().initial_nominal(), rub("1000"));
        assert_eq!(quote.terms().provenance(), &source("registry"));
        let features = quote.terms().features();
        assert_eq!(features.coupon, CouponType::Variable);
        assert_eq!(features.amortizing, Some(true));
        assert_eq!(features.has_offer, Some(true));
        assert_eq!(quote.mode(), &mode.key.mode);
        assert_eq!(quote.lot_size().get(), 3);
        assert_eq!(quote.settlement().date, "2027-01-11".parse().unwrap());
        assert_eq!(quote.settlement().provenance, source("venue"));
        assert_eq!(quote.settlement().current_nominal, rub("800"));
        assert_eq!(quote.clean_price().unwrap().money(), rub("776"));
        let price = quote.dirty_price().unwrap();
        assert_eq!(price.unit(), Unit::Security);
        assert_eq!(price.money(), rub("786"));
        assert_eq!(quote.purchase_price(), Ok(price));
    }

    #[test]
    fn distinguishes_unknown_estimated_and_confirmed_zero_interest() {
        let (terms, mode, mut data) = sample();
        for (interest, expected) in [
            (Unknown, Err(BondError::UnknownAccruedInterest)),
            (Scenario(rub("0")), Err(BondError::ScenarioAccruedInterest)),
            (Confirmed(rub("0")), Ok(rub("776"))),
        ] {
            data.accrued_interest = interest;
            let quote = BondQuote::new(terms.clone(), &mode, data.clone()).unwrap();
            assert_eq!(quote.clean_price().unwrap().money(), rub("776"));
            assert_eq!(quote.dirty_price().map(UnitPrice::money), expected);
            assert_eq!(quote.purchase_price().map(UnitPrice::money), expected);
        }
    }

    #[test]
    fn rejects_invalid_nominals_and_negative_interest() {
        let (terms, mode, mut data) = sample();
        let instrument = Instrument {
            id: mode.key.instrument.clone(),
            kind: AssetKind::Bond,
            issuer: IssuerLink::Unknown,
        };
        for nominal in [rub("-1"), rub("0")] {
            assert_eq!(
                BondTerms::new(&instrument, nominal, terms.features(), source("registry")),
                Err(BondError::InvalidNominal)
            );
            data.current_nominal = nominal;
            assert_eq!(
                BondQuote::new(terms.clone(), &mode, data.clone()),
                Err(BondError::InvalidNominal)
            );
        }
        data.current_nominal = rub("800");
        for interest in [Confirmed(rub("-0.01")), Scenario(rub("-1"))] {
            data.accrued_interest = interest;
            assert_eq!(
                BondQuote::new(terms.clone(), &mode, data.clone()),
                Err(ValueError::NegativeValue.into())
            );
        }
    }

    #[test]
    fn rejects_wrong_instrument_or_lot() {
        let (terms, mut mode, data) = sample();
        let share = Instrument {
            id: InstrumentId::new("A1").unwrap(),
            kind: AssetKind::Share,
            issuer: IssuerLink::Unknown,
        };
        assert_eq!(
            BondTerms::new(&share, rub("1000"), terms.features(), source("registry")),
            Err(BondError::NotBond)
        );
        mode.key.instrument = InstrumentId::new("B2").unwrap();
        assert_eq!(
            BondQuote::new(terms.clone(), &mode, data.clone()),
            Err(BondError::InstrumentMismatch)
        );
        mode.key.instrument = terms.instrument().clone();
        mode.lot_size = None;
        assert_eq!(
            BondQuote::new(terms, &mode, data),
            Err(BondError::MissingLotSize)
        );
    }

    #[test]
    fn keeps_settlement_currency_separate_without_converting() {
        let (terms, mut mode, mut data) = sample();
        let mismatch = BondError::Value(ValueError::CurrencyMismatch);
        data.current_nominal.currency = Currency::Usd;
        assert_eq!(
            BondQuote::new(terms.clone(), &mode, data.clone()),
            Err(mismatch)
        );
        data.current_nominal.currency = Currency::Rub;
        mode.currency = Currency::Usd;
        assert_eq!(
            BondQuote::new(terms.clone(), &mode, data.clone()),
            Err(mismatch)
        );
        data.accrued_interest = Confirmed(Money {
            currency: Currency::Usd,
            ..rub("10")
        });
        let quote = BondQuote::new(terms, &mode, data).unwrap();
        assert_eq!(quote.settlement_currency(), Currency::Usd);
        assert_eq!(quote.clean_price().unwrap().money(), rub("776"));
        assert_eq!(quote.dirty_price(), Err(mismatch));
        assert_eq!(quote.purchase_price(), Err(mismatch));
    }

    #[test]
    fn restricts_simple_purchase_without_losing_quote() {
        let (mut terms, mode, mut data) = sample();
        let base = terms.features();
        for features in [
            BondFeatures {
                indexed_nominal: Some(true),
                ..base
            },
            BondFeatures {
                substitution: Some(true),
                ..base
            },
            BondFeatures {
                currency_linked: Some(true),
                ..base
            },
            BondFeatures {
                currency_linked: None,
                ..base
            },
        ] {
            terms.features = features;
            let quote = BondQuote::new(terms.clone(), &mode, data.clone()).unwrap();
            assert_eq!(quote.terms().features(), features);
            assert_eq!(quote.dirty_price().unwrap().money(), rub("786"));
            assert_eq!(quote.purchase_price(), Err(BondError::UnsupportedTerms));
        }
        terms.features = base;
        data.accrued_interest = Confirmed(rub("0"));
        data.clean_percent = NominalPercent::new(Decimal::ZERO).unwrap();
        let quote = BondQuote::new(terms, &mode, data).unwrap();
        assert_eq!(quote.dirty_price().unwrap().money(), rub("0"));
        assert_eq!(quote.purchase_price(), Err(BondError::ZeroPrice));
    }

    #[test]
    fn preserves_sub_kopeck_precision_and_propagates_arithmetic_errors() {
        let (terms, mode, mut data) = sample();
        data.clean_percent = NominalPercent::new("101.00001".parse().unwrap()).unwrap();
        data.accrued_interest = Confirmed(rub("0.001"));
        let quote = BondQuote::new(terms.clone(), &mode, data.clone()).unwrap();
        assert_eq!(quote.dirty_price().unwrap().money(), rub("808.00108"));

        data.current_nominal = rub("0.000000000000000001");
        let quote = BondQuote::new(terms.clone(), &mode, data.clone()).unwrap();
        assert_eq!(quote.dirty_price(), Err(ValueError::PrecisionLoss.into()));

        data.current_nominal = rub("170141183460469231731.687303715884105727");
        data.clean_percent = NominalPercent::new("100".parse().unwrap()).unwrap();
        let quote = BondQuote::new(terms, &mode, data).unwrap();
        assert_eq!(quote.dirty_price(), Err(ValueError::Overflow.into()));
    }
}
