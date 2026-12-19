//! Сопоставимые годовые ряды выручки и чистой прибыли с динамикой относительно базового года.

use std::{error::Error, fmt};

use brokerist_domain::{
    instruments::IssuerId,
    provenance::{Date, Moment, SourceId},
    revisions::{select_revision, RevisionError},
    statements::{
        AccountingStandard, FactKey, Metric, PeriodKind, ReportingInterval, ReportingPerimeter,
        StatementFact, StatementPeriod, StatementValue,
    },
    values::{Currency, Decimal, Money, Rounding, ValueError},
};

/// Общие условия для обоих показателей и всех лет.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GrowthQuery {
    /// Единственный источник раскрытий.
    pub source: SourceId,
    /// Эмитент, общий для обоих рядов.
    pub issuer: IssuerId,
    /// Стандарт отчётности.
    pub standard: AccountingStandard,
    /// Периметр отчётности, включая идентификатор группы при консолидации.
    pub perimeter: ReportingPerimeter,
    /// Валюта исходных отчётов и итоговых сумм.
    pub currency: Currency,
    /// Включённый момент среза со смещением календаря источника.
    pub cutoff: Moment,
    /// Применяется один раз к итоговым процентам.
    pub rounding: Rounding,
}

/// Причина отклонения общего календаря. Индексы отсчитываются от нуля.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CalendarError {
    /// Нет начального года.
    Empty,
    /// Указан интервал другого вида.
    NotAnnual(usize),
    /// Интервал не начинается на следующий день после предыдущего.
    Discontinuous(usize),
}

impl fmt::Display for CalendarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("пустой диапазон финансовых лет"),
            Self::NotAnnual(i) => write!(f, "интервал с индексом {i} не является годовым"),
            Self::Discontinuous(i) => write!(f, "нарушена последовательность лет на индексе {i}"),
        }
    }
}

impl Error for CalendarError {}

/// Почему нет суммы в единицах валюты.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AmountError {
    /// Нет однозначной доступной редакции точного ключа.
    Revision(RevisionError),
    /// Источник не раскрыл число.
    Unknown,
    /// Показатель неприменим.
    NotApplicable,
    /// Ошибка приведения масштаба таблицы к единицам валюты.
    Conversion(ValueError),
}

/// Причина отсутствия процента. Недоступность суммы уточняет поле
/// [`GrowthPoint::amount`] соответствующего года.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChangeError {
    /// Нет суммы в первом году ряда.
    MissingBase,
    /// В первом году опубликован ноль.
    ZeroBase,
    /// В первом году опубликована отрицательная сумма.
    NegativeBase,
    /// Нет суммы в текущем году при пригодной базе.
    MissingCurrent,
    /// Ошибка расчёта процента, в том числе переполнение или потеря точности.
    Calculation(ValueError),
}

/// Один показатель за финансовый год.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GrowthPoint<'a> {
    /// Выбранная исходная запись, включая случаи пропуска числа и ошибки масштаба.
    /// Отсутствует только при [`AmountError::Revision`].
    pub fact: Option<&'a StatementFact>,
    /// Знаковая сумма с шагом 10⁻¹⁸ единицы валюты без округления.
    pub amount: Result<Money, AmountError>,
    /// (Сумма − база) × 100 / база, рост на 20 % кодируется числом 20.
    pub change_percent: Result<Decimal, ChangeError>,
}

/// Два показателя с одинаковыми границами года.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GrowthYear<'a> {
    /// Финансовый год с включёнными датами начала и окончания.
    pub period: ReportingInterval,
    /// Выручка.
    pub revenue: GrowthPoint<'a>,
    /// Чистая прибыль или убыток за период.
    pub net_income: GrowthPoint<'a>,
}

/// Срез с параметрами расчёта и общим календарём.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnnualGrowth<'a> {
    /// Параметры, общие для всех точек.
    pub query: GrowthQuery,
    /// По строке на каждый запрошенный год, от раннего к позднему.
    /// Первая строка содержит базовые точки обоих рядов.
    pub years: Vec<GrowthYear<'a>>,
}

/// Выбирает выручку и чистую прибыль по точным ключам и дате публикации.
///
/// Передай все интервалы [`PeriodKind::Year`] подряд в хронологическом порядке,
/// включая годы без фактов. Вид и границы года подтверждает адаптер.
/// Факты допустимы в любом порядке. Для заданного источника выбор выполняет
/// [`select_revision`]. Для среза за весь день задай последнее мгновение суток.
///
/// Суммы приводятся к единицам валюты без округления. Проценты вычисляются
/// от первого года отдельно по каждому показателю через [`Money::change_percent`].
/// Пропуски не сдвигают базу. Ошибки выбора, пересчёта и округления остаются
/// в соответствующих точках и не удаляют соседние значения.
///
/// # Errors
///
/// Возвращает [`CalendarError`] при пустом списке, негодовом интервале,
/// нарушении порядка, перекрытии или разрыве календаря.
pub fn annual_growth<'a>(
    facts: &'a [StatementFact],
    query: GrowthQuery,
    periods: &[ReportingInterval],
) -> Result<AnnualGrowth<'a>, CalendarError> {
    check_calendar(periods)?;
    let mut years: Vec<GrowthYear> = Vec::with_capacity(periods.len());
    for &period in periods {
        let base = years.first();
        years.push(GrowthYear {
            period,
            revenue: point(
                facts,
                &query,
                period,
                Metric::Revenue,
                base.map(|y| &y.revenue),
            ),
            net_income: point(
                facts,
                &query,
                period,
                Metric::NetIncome,
                base.map(|y| &y.net_income),
            ),
        });
    }
    Ok(AnnualGrowth { query, years })
}

fn check_calendar(periods: &[ReportingInterval]) -> Result<(), CalendarError> {
    if periods.is_empty() {
        return Err(CalendarError::Empty);
    }
    // У любой допустимой даты полночь в UTC представима, включая крайние годы.
    let midnight = |date: Date| Moment::new(date, 0, 0, 0, 0, 0).unwrap().unix_timestamp().0;
    for (i, &period) in periods.iter().enumerate() {
        if period.kind() != PeriodKind::Year {
            return Err(CalendarError::NotAnnual(i));
        }
        if i > 0 && midnight(period.bounds().0) - midnight(periods[i - 1].bounds().1) != 86_400 {
            return Err(CalendarError::Discontinuous(i));
        }
    }
    Ok(())
}

fn point<'a>(
    facts: &'a [StatementFact],
    query: &GrowthQuery,
    period: ReportingInterval,
    metric: Metric,
    base: Option<&GrowthPoint<'_>>,
) -> GrowthPoint<'a> {
    let key = FactKey {
        issuer: query.issuer.clone(),
        metric,
        standard: query.standard,
        perimeter: query.perimeter.clone(),
        currency: query.currency,
        period: StatementPeriod::Over(period),
    };
    let source_facts = facts
        .iter()
        .filter(|f| f.publication().revision.source() == &query.source);
    let selected = select_revision(source_facts, &key, query.cutoff);
    let fact = selected.as_ref().ok().copied();
    let amount = selected.map_err(AmountError::Revision).and_then(|f| {
        match f
            .amount_in_currency_units()
            .map_err(AmountError::Conversion)?
        {
            StatementValue::Published(money) => Ok(money),
            StatementValue::Unknown => Err(AmountError::Unknown),
            StatementValue::NotApplicable => Err(AmountError::NotApplicable),
        }
    });
    let base_amount = base.map_or(&amount, |p| &p.amount);
    let change_percent = change(&amount, base_amount, query.rounding);
    GrowthPoint {
        fact,
        amount,
        change_percent,
    }
}

fn change(
    current: &Result<Money, AmountError>,
    base: &Result<Money, AmountError>,
    rounding: Rounding,
) -> Result<Decimal, ChangeError> {
    let base = base.as_ref().map_err(|_| ChangeError::MissingBase)?;
    if base.amount == Decimal::ZERO {
        return Err(ChangeError::ZeroBase);
    }
    if base.amount < Decimal::ZERO {
        return Err(ChangeError::NegativeBase);
    }
    current
        .as_ref()
        .map_err(|_| ChangeError::MissingCurrent)?
        .change_percent(*base, rounding)
        .map_err(ChangeError::Calculation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use brokerist_domain::{
        instruments::ProviderKey,
        provenance::PublicationTime,
        statements::{
            ColumnRole, ConsolidationScope, StatementForm, StatementLine, StatementPublication,
        },
    };

    const MILLION: u64 = 1_000_000;

    fn at(day: u8, hour: u8) -> Moment {
        Moment::new(Date::new(2026, 3, day).unwrap(), hour, 0, 0, 0, 180).unwrap()
    }

    fn query() -> GrowthQuery {
        GrowthQuery {
            issuer: IssuerId::new("demo").unwrap(),
            source: SourceId::new("statements").unwrap(),
            standard: AccountingStandard::Ifrs,
            perimeter: ReportingPerimeter::Consolidated(ConsolidationScope::new("group").unwrap()),
            currency: Currency::Rub,
            cutoff: at(20, 12),
            rounding: Rounding::HalfAwayFromZero(2),
        }
    }

    fn interval(start: &str, end: &str) -> ReportingInterval {
        ReportingInterval::new(
            PeriodKind::Year,
            start.parse().unwrap(),
            end.parse().unwrap(),
        )
        .unwrap()
    }

    fn years() -> [ReportingInterval; 3] {
        [2023, 2024, 2025].map(|y| interval(&format!("{y}-01-01"), &format!("{y}-12-31")))
    }

    fn key(i: usize, metric: Metric) -> FactKey {
        let q = query();
        FactKey {
            issuer: q.issuer,
            metric,
            standard: q.standard,
            perimeter: q.perimeter,
            currency: q.currency,
            period: StatementPeriod::Over(years()[i]),
        }
    }

    fn publication(id: &str, day: u8) -> StatementPublication {
        StatementPublication {
            revision: ProviderKey::new(query().source, id).unwrap(),
            published_at: PublicationTime::Moment(at(day, 12)),
            received_at: at(28, 12),
        }
    }

    fn fact(
        key: FactKey,
        value: StatementValue<Decimal>,
        scale: u64,
        p: StatementPublication,
    ) -> StatementFact {
        let line = StatementLine::new(
            StatementForm::IncomeStatement,
            format!("https://example.invalid/{}.pdf", p.revision.as_str()),
            None,
            format!("{:?} {:?}", key.metric, key.period),
            ColumnRole::Current,
        )
        .unwrap();
        StatementFact::new(key, value, scale, p, line).unwrap()
    }

    fn number(value: &str) -> StatementValue<Decimal> {
        StatementValue::Published(value.parse().unwrap())
    }

    fn revenue(i: usize, value: &str) -> StatementFact {
        fact(
            key(i, Metric::Revenue),
            number(value),
            MILLION,
            publication("v1", 10),
        )
    }

    fn profit(i: usize, value: &str) -> StatementFact {
        fact(
            key(i, Metric::NetIncome),
            number(value),
            MILLION,
            publication("v1", 10),
        )
    }

    fn rubles(amount: &str) -> Result<Money, AmountError> {
        Ok(Money {
            amount: amount.parse().unwrap(),
            currency: Currency::Rub,
        })
    }

    #[test]
    fn compares_both_series_to_first_year_and_preserves_input_links() {
        let facts = [
            profit(2, "12"),
            revenue(1, "120"),
            revenue(0, "100"),
            profit(1, "8"),
            profit(0, "10"),
            revenue(2, "150"),
        ];
        let result = annual_growth(&facts, query(), &years()).unwrap();
        assert_eq!(result.query, query());
        assert_eq!(result.years.len(), 3);
        for (i, row) in result.years.iter().enumerate() {
            assert_eq!(row.period, years()[i]);
            for (p, index, sum, pct) in [
                (
                    &row.revenue,
                    [2, 1, 5][i],
                    ["100000000", "120000000", "150000000"][i],
                    ["0", "20", "50"][i],
                ),
                (
                    &row.net_income,
                    [4, 3, 0][i],
                    ["10000000", "8000000", "12000000"][i],
                    ["0", "-20", "20"][i],
                ),
            ] {
                assert!(std::ptr::eq(p.fact.unwrap(), &facts[index]));
                assert_eq!(p.amount, rubles(sum));
                assert_eq!(p.change_percent, Ok(pct.parse().unwrap()));
            }
        }
    }

    #[test]
    fn zero_or_negative_base_disables_only_one_line() {
        for (value, error) in [
            ("0", ChangeError::ZeroBase),
            ("-5", ChangeError::NegativeBase),
        ] {
            let facts = [
                profit(0, value),
                profit(2, "7"),
                revenue(0, "2"),
                revenue(2, "3"),
            ];
            let rows = annual_growth(&facts, query(), &years()).unwrap().years;
            for row in &rows {
                assert_eq!(row.net_income.change_percent, Err(error));
            }
            assert_eq!(rows[0].net_income.fact, Some(&facts[0]));
            assert_eq!(rows[2].net_income.amount, rubles("7000000"));
            assert_eq!(rows[2].revenue.change_percent, Ok("50".parse().unwrap()));
        }
    }

    #[test]
    fn keeps_gaps_and_never_uses_a_later_base() {
        let facts = [
            revenue(0, "100"),
            revenue(2, "125"),
            profit(1, "10"),
            profit(2, "12"),
        ];
        let rows = annual_growth(&facts, query(), &years()).unwrap().years;
        let gap = &rows[1].revenue;
        assert_eq!(gap.fact, None);
        assert_eq!(
            gap.amount,
            Err(AmountError::Revision(RevisionError::NoMatchingFact))
        );
        assert_eq!(gap.change_percent, Err(ChangeError::MissingCurrent));
        assert_eq!(rows[2].revenue.change_percent, Ok("25".parse().unwrap()));
        assert_eq!(rows[2].net_income.amount, rubles("12000000"));
        assert_eq!(
            rows[2].net_income.change_percent,
            Err(ChangeError::MissingBase)
        );
    }

    #[test]
    fn filters_incompatible_reports_and_uses_exact_fiscal_dates() {
        let periods = [
            interval("2022-07-01", "2023-06-30"),
            interval("2023-07-01", "2024-06-30"),
        ];
        let mut target = key(1, Metric::NetIncome);
        target.period = StatementPeriod::Over(periods[1]);
        let mut other_source = publication("v2", 12);
        other_source.revision = ProviderKey::new(SourceId::new("other").unwrap(), "v2").unwrap();
        let mut facts = vec![
            profit(1, "77"),
            fact(target.clone(), number("77"), MILLION, other_source),
        ];
        for other in [
            FactKey {
                issuer: IssuerId::new("other").unwrap(),
                ..target.clone()
            },
            FactKey {
                currency: Currency::Usd,
                ..target.clone()
            },
            FactKey {
                standard: AccountingStandard::Ras,
                ..target.clone()
            },
            FactKey {
                perimeter: ReportingPerimeter::Separate,
                ..target.clone()
            },
            FactKey {
                perimeter: ReportingPerimeter::Consolidated(
                    ConsolidationScope::new("other").unwrap(),
                ),
                ..target.clone()
            },
            FactKey {
                metric: Metric::NetIncomeAttributableToOwners,
                ..target.clone()
            },
            FactKey {
                period: StatementPeriod::Over(
                    ReportingInterval::new(
                        PeriodKind::TrailingTwelveMonths,
                        periods[1].bounds().0,
                        periods[1].bounds().1,
                    )
                    .unwrap(),
                ),
                ..target.clone()
            },
        ] {
            facts.push(fact(other, number("77"), MILLION, publication("v2", 12)));
        }
        let rows = annual_growth(&facts, query(), &periods).unwrap().years;
        assert_eq!(
            rows[1].net_income.amount,
            Err(AmountError::Revision(RevisionError::NoMatchingFact))
        );
        facts.push(fact(target, number("8"), MILLION, publication("v1", 10)));
        let rows = annual_growth(&facts, query(), &periods).unwrap().years;
        assert_eq!(rows[1].net_income.amount, rubles("8000000"));
    }

    #[test]
    fn revises_the_base_at_publication_and_converts_thousands_exactly() {
        let facts = [
            fact(
                key(0, Metric::Revenue),
                number("125000"),
                1_000,
                publication("v2", 20),
            ),
            revenue(2, "150"),
            revenue(0, "100"),
        ];
        for (hour, index, sum, pct) in [(11, 2, "100000000", "50"), (12, 0, "125000000", "20")] {
            let q = GrowthQuery {
                cutoff: at(20, hour),
                ..query()
            };
            let rows = annual_growth(&facts, q, &years()).unwrap().years;
            assert_eq!(rows[0].revenue.fact, Some(&facts[index]));
            assert_eq!(rows[0].revenue.amount, rubles(sum));
            assert_eq!(rows[2].revenue.change_percent, Ok(pct.parse().unwrap()));
        }
    }

    #[test]
    fn retains_disclosed_absence_instead_of_falling_back() {
        let facts = [
            revenue(0, "100"),
            fact(
                key(0, Metric::Revenue),
                StatementValue::NotApplicable,
                1,
                publication("v2", 20),
            ),
            fact(
                key(1, Metric::NetIncome),
                StatementValue::Unknown,
                1,
                publication("v2", 20),
            ),
        ];
        let rows = annual_growth(&facts, query(), &years()).unwrap().years;
        assert_eq!(rows[0].revenue.fact, Some(&facts[1]));
        assert_eq!(rows[0].revenue.amount, Err(AmountError::NotApplicable));
        assert_eq!(rows[1].net_income.fact, Some(&facts[2]));
        assert_eq!(rows[1].net_income.amount, Err(AmountError::Unknown));
    }

    #[test]
    fn exposes_revision_errors_without_losing_other_years() {
        let facts = [
            revenue(0, "100"),
            revenue(1, "1"),
            revenue(1, "2"),
            fact(
                key(2, Metric::Revenue),
                number("150"),
                MILLION,
                publication("future", 21),
            ),
            profit(0, "10"),
            profit(1, "0"),
            profit(2, "-2"),
        ];
        let rows = annual_growth(&facts, query(), &years()).unwrap().years;
        assert_eq!(
            rows[1].revenue.amount,
            Err(AmountError::Revision(RevisionError::ConflictingRevision {
                revision: publication("v1", 10).revision,
            }))
        );
        assert_eq!(
            rows[2].revenue.amount,
            Err(AmountError::Revision(RevisionError::NotYetPublished))
        );
        assert_eq!(
            rows[1].net_income.change_percent,
            Ok("-100".parse().unwrap())
        );
        assert_eq!(
            rows[2].net_income.change_percent,
            Ok("-120".parse().unwrap())
        );
    }

    #[test]
    fn preserves_amounts_and_sources_on_numeric_errors() {
        let facts = [
            revenue(0, "3"),
            revenue(1, "2"),
            revenue(2, "100000000000000000"),
            profit(0, "0.000000000000000001"),
            profit(1, "1000"),
        ];
        let rows = annual_growth(&facts, query(), &years()).unwrap().years;
        assert_eq!(
            rows[1].revenue.change_percent,
            Ok("-33.33".parse().unwrap())
        );
        assert_eq!(
            rows[2].revenue.amount,
            Err(AmountError::Conversion(ValueError::Overflow))
        );
        assert_eq!(rows[2].revenue.fact, Some(&facts[2]));
        assert_eq!(rows[1].net_income.amount, rubles("1000000000"));
        assert_eq!(
            rows[1].net_income.change_percent,
            Err(ChangeError::Calculation(ValueError::Overflow))
        );
        let exact = GrowthQuery {
            rounding: Rounding::Exact,
            ..query()
        };
        let rows = annual_growth(&facts, exact, &years()).unwrap().years;
        assert_eq!(
            rows[1].revenue.change_percent,
            Err(ChangeError::Calculation(ValueError::PrecisionLoss))
        );
        assert_eq!(rows[1].revenue.amount, rubles("2000000"));
    }

    #[test]
    fn rejects_invalid_calendars_but_allows_empty_input() {
        assert_eq!(annual_growth(&[], query(), &[]), Err(CalendarError::Empty));
        let [a, b, c] = years();
        let quarter = ReportingInterval::new(
            PeriodKind::Quarter,
            a.bounds().0,
            "2023-03-31".parse().unwrap(),
        )
        .unwrap();
        assert_eq!(
            annual_growth(&[], query(), &[quarter]),
            Err(CalendarError::NotAnnual(0))
        );
        for periods in [
            [a, a],
            [b, a],
            [a, c],
            [a, interval("2023-12-31", "2024-12-30")],
        ] {
            assert_eq!(
                annual_growth(&[], query(), &periods),
                Err(CalendarError::Discontinuous(1))
            );
        }
        let result = annual_growth(&[], query(), &[a]).unwrap();
        assert_eq!(result.years.len(), 1);
        assert_eq!(
            result.years[0].revenue.change_percent,
            Err(ChangeError::MissingBase)
        );
    }
}
