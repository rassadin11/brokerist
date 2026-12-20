//! Автономные эталоны для сверки с прототипом, см. docs/acceptance.md.

#[path = "issuer_journey/fixtures.rs"]
mod fixtures;

use brokerist_analytics::{
    explanation::{explain, Series, View},
    flows::{calculate_flows, Coverage, FlowError},
    growth::{annual_growth, AmountError, ChangeError},
    purchase::calculate_purchase,
};
use brokerist_domain::{
    candles::{
        Adjustment, Candle, CandleKey, CandleObservation, CandlePeriod, CandleStatus, Interval,
        Ohlc, PriceUnit, SessionComposition, SessionKind, TradingSession,
    },
    instruments::{InstrumentId, TradingKey, TradingModeId},
    provenance::{Date, Moment, ObservationValue::*, Provenance, SourceId},
    revisions::RevisionError,
    schedule::{EventKind::*, ScheduleError},
    series::{CandleSeries, SeriesError, SeriesUpdate},
    statements::StatementPeriod,
    values::{Currency, Lots, Unit},
};
use fixtures::{catalog, dividends, query, quote, reports, rub, schedule, TestResult};

#[test]
fn both_share_classes_lead_to_the_same_flows_as_direct_selection() -> TestResult {
    let catalog = catalog()?;
    let source = SourceId::new("demo-disclosure")?;
    let history = dividends(&catalog, &source)?;
    let (periods, facts) = reports()?;

    let direct = catalog.instrument(&InstrumentId::new("B1")?).unwrap();
    let direct_quote = quote(&catalog, direct)?;
    let calendar = schedule(&direct_quote, Confirmed(rub("50")))?;
    let buy = calculate_purchase(&direct_quote, rub("10000"), rub("20"))?;
    let flows = calculate_flows(&buy, &calendar, Coverage::Complete)?;
    assert_eq!(buy.lots(), Lots(10));
    assert_eq!(buy.quantity().amount(), "10".parse()?);
    assert_eq!(buy.clean_cost(), rub("9700"));
    assert_eq!(buy.accrued_interest(), rub("100"));
    assert_eq!(buy.commission(), rub("20"));
    assert_eq!(buy.total(), rub("9820"));
    assert_eq!(buy.remainder(), rub("180"));
    let july = "2027-07-10".parse()?;
    let maturity = "2028-01-10".parse()?;
    assert_eq!(
        flows
            .payments
            .iter()
            .map(|p| (p.event.date, p.event.kind, p.amount))
            .collect::<Vec<_>>(),
        [
            (july, Coupon, rub("500")),
            (maturity, Coupon, rub("500")),
            (maturity, Redemption, rub("10000"))
        ]
    );
    assert_eq!(flows.coupons, rub("1000"));
    assert_eq!(flows.principal, rub("10000"));
    assert_eq!(flows.total, rub("11000"));
    assert_eq!(flows.profit, rub("1180"));

    for (id, amount) in [("A1", "3"), ("A2", "5")] {
        let share = catalog.instrument(&InstrumentId::new(id)?).unwrap();
        let paid: Vec<_> = history.payments_for(&share.id, &source).collect();
        assert_eq!(paid.len(), 1);
        assert_eq!(paid[0].instrument, share.id);
        assert_eq!(paid[0].payment_date, Some("2025-06-18".parse()?));
        assert_eq!(paid[0].amount_per_share, rub(amount));

        let issuer = share.issuer.confirmed_issuer().unwrap();
        let growth = annual_growth(&facts, query(issuer)?, &periods)?;
        assert_eq!(growth.years.len(), 3);
        for (i, year) in growth.years.iter().enumerate() {
            assert_eq!(year.period, periods[i]);
            assert_eq!(
                year.revenue.amount,
                Ok(rub(["100000000", "120000000", "150000000"][i]))
            );
            assert_eq!(
                year.net_income.amount,
                Ok(rub(["10000000", "8000000", "12000000"][i]))
            );
            assert_eq!(
                year.revenue.change_percent,
                Ok(["0", "20", "50"][i].parse()?)
            );
            assert_eq!(
                year.net_income.change_percent,
                Ok(["0", "-20", "20"][i].parse()?)
            );
        }
        for (series, formula) in [
            (
                Series::Revenue,
                "(150000000 − 100000000) × 100 / 100000000 → +50%",
            ),
            (
                Series::NetIncome,
                "(12000000 − 10000000) × 100 / 10000000 → +20%",
            ),
        ] {
            let point = explain(&growth, 2, series, View::ChangePercent)?;
            assert!(point.text.contains(formula));
            let base = point.base.unwrap().fact.unwrap();
            let current = point.current.fact.unwrap();
            assert_eq!(
                base.line().document_url(),
                "https://example.invalid/2023.pdf"
            );
            assert_eq!(
                current.line().document_url(),
                "https://example.invalid/2025.pdf"
            );
        }

        let bonds: Vec<_> = catalog.bonds_for_instrument(&share.id).unwrap().collect();
        assert_eq!(bonds, [direct]);
        let linked_quote = quote(&catalog, bonds[0])?;
        let linked_buy = calculate_purchase(&linked_quote, rub("10000"), rub("20"))?;
        assert_eq!(
            calculate_flows(&linked_buy, &calendar, Coverage::Complete)?,
            flows
        );
    }

    let namesake = catalog.instrument(&InstrumentId::new("B2")?).unwrap();
    assert_ne!(
        namesake.issuer.confirmed_issuer(),
        direct.issuer.confirmed_issuer()
    );
    let other_calendar = schedule(&quote(&catalog, namesake)?, Confirmed(rub("50")))?;
    assert_eq!(
        calculate_flows(&buy, &other_calendar, Coverage::Complete),
        Err(FlowError::Schedule(ScheduleError::InstrumentMismatch))
    );
    Ok(())
}

#[test]
fn missing_reports_leave_gaps_and_preserve_the_base_year() -> TestResult {
    let catalog = catalog()?;
    let share = catalog.instrument(&InstrumentId::new("A1")?).unwrap();
    let query = query(share.issuer.confirmed_issuer().unwrap())?;
    let (periods, mut facts) = reports()?;
    facts.retain(|f| f.key().period != StatementPeriod::Over(periods[1]));
    let gap = annual_growth(&facts, query.clone(), &periods)?;
    let empty = annual_growth(&[], query, &periods)?;
    for (series, last) in [(Series::Revenue, "50"), (Series::NetIncome, "20")] {
        let middle = explain(&gap, 1, series, View::ChangePercent)?;
        assert!(middle.current.fact.is_none());
        assert_eq!(
            middle.current.amount,
            Err(AmountError::Revision(RevisionError::NoMatchingFact))
        );
        assert_eq!(
            middle.current.change_percent,
            Err(ChangeError::MissingCurrent)
        );
        assert!(middle.text.contains("нет суммы за выбранный год"));
        let end = explain(&gap, 2, series, View::ChangePercent)?;
        assert_eq!(end.current.change_percent, Ok(last.parse()?));

        let missing = explain(&empty, 2, series, View::ChangePercent)?;
        assert!(missing.current.fact.is_none());
        assert!(missing.base.unwrap().fact.is_none());
        assert_eq!(
            missing.current.change_percent,
            Err(ChangeError::MissingBase)
        );
        assert!(missing.text.contains("нет суммы за базовый год"));
    }
    Ok(())
}

#[test]
fn changing_budget_or_coupon_invalidates_previous_profit() -> TestResult {
    let catalog = catalog()?;
    let bond = catalog.instrument(&InstrumentId::new("B1")?).unwrap();
    let quote = quote(&catalog, bond)?;
    let calendar = schedule(&quote, Confirmed(rub("50")))?;
    let buy = calculate_purchase(&quote, rub("10000"), rub("20"))?;
    let original = calculate_flows(&buy, &calendar, Coverage::Complete)?;
    assert_eq!(original.profit, rub("1180"));

    let skipped = calculate_purchase(&quote, rub("999"), rub("20"))?;
    assert_eq!(skipped.lots(), Lots(0));
    assert_eq!(skipped.commission(), rub("0"));
    assert_eq!(skipped.total(), rub("0"));
    assert_eq!(skipped.remainder(), rub("999"));
    assert_eq!(
        calculate_flows(&skipped, &calendar, Coverage::Complete),
        Err(FlowError::NoPurchase)
    );

    let restored = calculate_purchase(&quote, rub("10000"), rub("20"))?;
    let incomplete = schedule(&quote, Unknown)?;
    assert_eq!(incomplete.entries().len(), 4);
    assert_eq!(incomplete.entries()[1].event.amount, Unknown);
    assert_eq!(
        calculate_flows(&restored, &incomplete, Coverage::Complete),
        Err(FlowError::UnknownAmount("2027-07-10".parse()?, Coupon))
    );
    assert_eq!(
        calculate_flows(&restored, &calendar, Coverage::Complete)?,
        original
    );
    Ok(())
}

#[test]
fn daily_charts_keep_fractional_prices_and_base_volumes() -> TestResult {
    use PriceUnit::{CurrencyPerUnit, NominalPercent};
    let catalog = catalog()?;
    let date = Date::new(2025, 2, 18)?;
    let received_at = Moment::new(date, 12, 25, 0, 0, 0)?;
    let moscow = |hour| Moment::new(date, hour, 0, 0, 0, 180);
    let calendar = [
        TradingSession::new(date, SessionKind::Morning, moscow(7)?, moscow(10)?)?,
        TradingSession::new(date, SessionKind::Main, moscow(10)?, moscow(18)?)?,
        TradingSession::new(date, SessionKind::Evening, moscow(18)?, moscow(22)?)?,
    ];
    let exchange =
        CandlePeriod::exchange_calendar(Interval::Day, date, SessionComposition::All, &calendar)?;
    let spot = CandlePeriod::utc(Interval::Day, received_at)?;
    let mut btc = None;
    // Последние открытые свечи 1d из демонстрационного снимка T022.
    for (id, mode, period, price_unit, unit, [open, high, low, close, volume]) in [
        (
            "A1",
            "demo/main",
            exchange,
            CurrencyPerUnit(Currency::Rub),
            Unit::Security,
            ["93727.46", "94356.03", "91826.76", "92340.60", "8712"],
        ),
        (
            "A2",
            "demo/main",
            exchange,
            CurrencyPerUnit(Currency::Rub),
            Unit::Security,
            ["900.65", "907.83", "878.93", "884.80", "8712"],
        ),
        (
            "B1",
            "demo/bonds",
            exchange,
            NominalPercent,
            Unit::Security,
            ["98", "98.34", "96.97", "97.25", "8712"],
        ),
        (
            "BTCUSDT",
            "demo-spot/spot",
            spot,
            CurrencyPerUnit(Currency::Usdt),
            Unit::Btc,
            ["98127.8", "98675.9", "95835.35", "96283.4", "7.349375"],
        ),
        (
            "ETHUSDT",
            "demo-spot/spot",
            spot,
            CurrencyPerUnit(Currency::Usdt),
            Unit::Eth,
            ["2766.84", "2789.52", "2698.26", "2716.8", "7.349375"],
        ),
    ] {
        let source = SourceId::new(if unit == Unit::Security {
            "Демо-биржа"
        } else {
            "Демо-спот"
        })?;
        let key = CandleKey {
            trading: TradingKey {
                instrument: InstrumentId::new(id)?,
                mode: TradingModeId::new(mode)?,
            },
            source: source.clone(),
            interval: Interval::Day,
            sessions: period.sessions(),
            price_unit,
            volume_unit: unit,
            adjustment: Adjustment::AsTraded,
        };
        let prices = Ohlc {
            open: open.parse()?,
            high: high.parse()?,
            low: low.parse()?,
            close: close.parse()?,
        };
        let observation = CandleObservation {
            provenance: Provenance {
                source,
                source_reference: None,
                trading_date: period.trading_date(),
                event_at: None,
                published_at: None,
                received_at,
            },
            source_start: Some(period.start()),
            source_end: None,
        };
        let candle = Candle::new(
            &catalog,
            key.clone(),
            period,
            prices,
            volume.parse()?,
            CandleStatus::Open,
            observation,
        )?;
        let mut series = CandleSeries::new(key, vec![candle.clone()])?;
        assert_eq!(series.update(candle.clone())?, SeriesUpdate::Unchanged);
        assert_eq!(series.candles().len(), 1);
        let point = &series.candles()[0];
        assert_eq!(point.status(), CandleStatus::Open);
        assert_eq!(point.prices(), prices);
        assert_eq!(point.volume().unit(), unit);
        assert_eq!(point.volume().amount(), volume.parse()?);
        assert_eq!(series.key().price_unit, price_unit);
        assert!(point.period().start() <= received_at && received_at < point.period().end());
        if unit == Unit::Btc {
            btc = Some(candle);
        } else if unit == Unit::Eth {
            assert_eq!(
                series.update(btc.take().unwrap()),
                Err(SeriesError::KeyMismatch)
            );
            assert_eq!(series.candles(), [candle]);
        }
    }
    Ok(())
}
