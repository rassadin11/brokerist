use brokerist_analytics::growth::GrowthQuery;
use brokerist_domain::{
    bonds::{BondFeatures, BondQuote, BondTerms, CouponType, IssuerCategory, Settlement},
    dividends::{DividendEvent, DividendHistory, DividendStage},
    instruments::{
        AssetKind, Catalog, CryptoAsset, Instrument, InstrumentId, Issuer, IssuerId, IssuerLink,
        ProviderKey, TradingKey, TradingMode, TradingModeId,
    },
    provenance::{Date, Moment, ObservationValue, Provenance, PublicationTime, SourceId},
    schedule::{BondEvent, BondSchedule, EventKind},
    statements::{
        AccountingStandard, ColumnRole, ConsolidationScope, FactKey, Metric, PeriodKind,
        ReportingInterval, ReportingPerimeter, StatementFact, StatementForm, StatementLine,
        StatementPeriod, StatementPublication, StatementValue,
    },
    values::{Currency, LotSize, Money, NominalPercent, Rounding},
};

pub(super) type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

pub(super) fn rub(value: &str) -> Money {
    Money {
        amount: value.parse().unwrap(),
        currency: Currency::Rub,
    }
}

pub(super) fn catalog() -> TestResult<Catalog> {
    let mut catalog = Catalog::default();
    let company = IssuerId::new("issuer-1")?;
    let namesake = IssuerId::new("issuer-2")?;
    for id in [&company, &namesake] {
        catalog.insert_issuer(Issuer {
            id: id.clone(),
            name: "Орион".into(),
        })?;
    }
    let registry = SourceId::new("demo-registry")?;
    let confirmed = |issuer: &IssuerId, id| IssuerLink::Confirmed {
        issuer: issuer.clone(),
        evidence: ProviderKey::new(registry.clone(), id).unwrap(),
    };
    for (id, kind, ticker, issuer) in [
        ("A1", AssetKind::Share, "ORION", confirmed(&company, "A1")),
        ("A2", AssetKind::Share, "ORIONP", confirmed(&company, "A2")),
        ("B1", AssetKind::Bond, "B1", confirmed(&company, "B1")),
        ("B2", AssetKind::Bond, "B2", confirmed(&namesake, "B2")),
        (
            "B3",
            AssetKind::Bond,
            "B3",
            IssuerLink::Unconfirmed(company.clone()),
        ),
        (
            "BTCUSDT",
            AssetKind::CryptoPair(CryptoAsset::Btc),
            "BTC/USDT",
            IssuerLink::Unknown,
        ),
        (
            "ETHUSDT",
            AssetKind::CryptoPair(CryptoAsset::Eth),
            "ETH/USDT",
            IssuerLink::Unknown,
        ),
    ] {
        let (mode, currency, lot_size) = match kind {
            AssetKind::Share => ("demo/main", Currency::Rub, Some(LotSize::new(1)?)),
            AssetKind::Bond => ("demo/bonds", Currency::Rub, Some(LotSize::new(1)?)),
            AssetKind::CryptoPair(_) => ("demo-spot/spot", Currency::Usdt, None),
        };
        let instrument = InstrumentId::new(id)?;
        catalog.insert_instrument(Instrument {
            id: instrument.clone(),
            kind,
            issuer,
        })?;
        catalog.insert_trading_mode(TradingMode {
            key: TradingKey {
                instrument,
                mode: TradingModeId::new(mode)?,
            },
            ticker: ticker.into(),
            currency,
            lot_size,
        })?;
    }
    Ok(catalog)
}

pub(super) fn dividends(catalog: &Catalog, source: &SourceId) -> TestResult<DividendHistory> {
    let mut history = DividendHistory::default();
    for (id, amount) in [("A1", "3"), ("A2", "5")] {
        let event = DividendEvent {
            instrument: InstrumentId::new(id)?,
            message_id: "paid".into(),
            revision: 1,
            decision_id: Some("demo-decision".into()),
            stage: DividendStage::Paid {
                coverage: Some("номинальные держатели".into()),
            },
            amount_per_share: rub(amount),
            record_date: Some("2025-06-10".parse()?),
            payment_date: Some("2025-06-18".parse()?),
            payment_deadline: Some("2025-06-30".parse()?),
            provenance: Provenance {
                source: source.clone(),
                source_reference: Some("https://example.invalid/demo-paid".into()),
                trading_date: None,
                event_at: None,
                published_at: None,
                received_at: Moment::from_unix_timestamp(1_751_155_200, 0)?,
            },
        };
        history.insert(catalog, event.clone())?;
        history.insert(catalog, event)?;
    }
    Ok(history)
}

pub(super) fn query(issuer: &IssuerId) -> TestResult<GrowthQuery> {
    Ok(GrowthQuery {
        source: SourceId::new("demo-statements")?,
        issuer: issuer.clone(),
        standard: AccountingStandard::Ifrs,
        perimeter: ReportingPerimeter::Consolidated(ConsolidationScope::new("demo-group")?),
        currency: Currency::Rub,
        cutoff: Moment::new(Date::new(2026, 3, 20)?, 23, 59, 59, 999_999_999, 180)?,
        rounding: Rounding::HalfAwayFromZero(2),
    })
}

pub(super) fn reports() -> TestResult<(Vec<ReportingInterval>, Vec<StatementFact>)> {
    let company = query(&IssuerId::new("issuer-1")?)?;
    let mut periods = Vec::new();
    let mut facts = Vec::new();
    for (year, revenue, profit) in [(2023, "100", "10"), (2024, "120", "8"), (2025, "150", "12")] {
        let period = ReportingInterval::new(
            PeriodKind::Year,
            Date::new(year, 1, 1)?,
            Date::new(year, 12, 31)?,
        )?;
        periods.push(period);
        let date = Date::new(year + 1, 3, 20)?;
        let publication = StatementPublication {
            revision: ProviderKey::new(company.source.clone(), format!("{year}-v1"))?,
            published_at: PublicationTime::Date(date),
            received_at: Moment::new(date, 15, 0, 0, 0, 180)?,
        };
        for (metric, value) in [(Metric::Revenue, revenue), (Metric::NetIncome, profit)] {
            let line = StatementLine::new(
                StatementForm::IncomeStatement,
                format!("https://example.invalid/{year}.pdf"),
                None,
                format!("{metric:?}, {year}"),
                ColumnRole::Current,
            )?;
            let key = FactKey {
                issuer: company.issuer.clone(),
                metric,
                standard: company.standard,
                perimeter: company.perimeter.clone(),
                currency: company.currency,
                period: StatementPeriod::Over(period),
            };
            facts.push(StatementFact::new(
                key,
                StatementValue::Published(value.parse()?),
                1_000_000,
                publication.clone(),
                line,
            )?);
        }
    }
    Ok((periods, facts))
}

pub(super) fn quote(catalog: &Catalog, bond: &Instrument) -> TestResult<BondQuote> {
    let mode = catalog
        .trading_mode(&TradingKey {
            instrument: bond.id.clone(),
            mode: TradingModeId::new("demo/bonds")?,
        })
        .unwrap();
    let trade_date = "2027-01-08".parse()?;
    let provenance = Provenance {
        source: SourceId::new("demo-venue")?,
        source_reference: Some(format!("demo/bonds/{}", bond.id.as_str())),
        trading_date: Some(trade_date),
        event_at: None,
        published_at: None,
        received_at: Moment::new(trade_date, 15, 0, 0, 0, 180)?,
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
    let terms = BondTerms::new(bond, rub("1000"), features, provenance.clone())?;
    let settlement = Settlement {
        date: "2027-01-11".parse()?,
        current_nominal: rub("1000"),
        clean_percent: NominalPercent::new("97".parse()?)?,
        accrued_interest: ObservationValue::Confirmed(rub("10")),
        provenance,
    };
    Ok(BondQuote::new(terms, mode, settlement)?)
}

pub(super) fn schedule(
    quote: &BondQuote,
    july: ObservationValue<Money>,
) -> TestResult<BondSchedule> {
    use EventKind::{Coupon, Redemption};
    use ObservationValue::Confirmed;
    let terms = quote.terms();
    let event = |date, kind, amount| BondEvent {
        instrument: terms.instrument().clone(),
        date,
        kind,
        amount,
        last_eligible_settlement: Some(date),
        provenance: terms.provenance().clone(),
    };
    let maturity = "2028-01-10".parse()?;
    let events = vec![
        event("2027-01-10".parse()?, Coupon, Confirmed(rub("50"))),
        event("2027-07-10".parse()?, Coupon, july),
        event(maturity, Coupon, Confirmed(rub("50"))),
        event(maturity, Redemption, Confirmed(rub("1000"))),
    ];
    Ok(BondSchedule::new(terms.clone(), events)?)
}
