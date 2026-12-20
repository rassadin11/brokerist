//! Текст для выбранной точки годовой динамики и ссылки на исходные данные.

use std::{error::Error, fmt};

use brokerist_domain::{
    provenance::{Moment, PublicationTime},
    statements::{
        AccountingStandard, ColumnRole, ReportingPerimeter, StatementForm, StatementValue,
    },
    values::{Currency, Decimal, Rounding},
};

use crate::growth::{AmountError, AnnualGrowth, ChangeError, GrowthPoint, GrowthYear};

/// Показатель одного из двух рядов [годового среза](AnnualGrowth).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Series {
    /// Выручка за год.
    Revenue,
    /// Общая чистая прибыль или убыток за год.
    NetIncome,
}

impl Series {
    fn point<'a>(self, year: &'a GrowthYear<'_>) -> &'a GrowthPoint<'a> {
        match self {
            Self::Revenue => &year.revenue,
            Self::NetIncome => &year.net_income,
        }
    }
}

/// Какое значение выбрано на графике.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum View {
    /// Сумма в единицах валюты отчёта.
    Amount,
    /// Изменение в процентах к первому году.
    ChangePercent,
}

/// Текст и данные для перехода к публикациям без разбора строки.
#[derive(Debug)]
pub struct Explanation<'a> {
    /// Обычный текст с переносами строк, включая внешние данные из отчёта.
    pub text: String,
    /// Выбранная точка. Ссылка на документ доступна через `current.fact`.
    pub current: &'a GrowthPoint<'a>,
    /// В режиме процентов всегда содержит точку первого года, даже при пропуске суммы.
    pub base: Option<&'a GrowthPoint<'a>>,
}

/// Для такого индекса в запрошенном диапазоне нет финансового года.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnknownPoint {
    /// Индекс с нуля.
    pub index: usize,
    /// Число лет в срезе.
    pub years: usize,
}

impl fmt::Display for UnknownPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "нет точки с индексом {} в ряду из {} лет",
            self.index, self.years
        )
    }
}

impl Error for UnknownPoint {}

/// Объясняет точку неизменённого результата [`annual_growth`](crate::growth::annual_growth).
///
/// Индекс отсчитывается с нуля от первого финансового года, включая пропуски.
/// Суммы в единицах валюты с шагом 10⁻¹⁸ и проценты с заданным в запросе
/// округлением выводятся без пересчёта. В режиме процентов база всегда
/// из первого года того же ряда. Недоступность данных объясняется в тексте.
///
/// # Errors
///
/// Возвращает [`UnknownPoint`], если `index` выходит за границы `growth.years`.
pub fn explain<'a>(
    growth: &'a AnnualGrowth<'_>,
    index: usize,
    series: Series,
    view: View,
) -> Result<Explanation<'a>, UnknownPoint> {
    let year = growth.years.get(index).ok_or(UnknownPoint {
        index,
        years: growth.years.len(),
    })?;
    let meaning = match series {
        Series::Revenue => "Выручка — доход от основной деятельности до вычета расходов.",
        Series::NetIncome => "Чистая прибыль — результат после расходов и налогов. Отрицательная сумма означает убыток.",
    };
    let current = series.point(year);
    let query = &growth.query;
    let standard = match query.standard {
        AccountingStandard::Ifrs => "МСФО",
        AccountingStandard::Ras => "РСБУ",
    };
    let perimeter = match &query.perimeter {
        ReportingPerimeter::Separate => "отдельная отчётность".to_owned(),
        ReportingPerimeter::Consolidated(group) => format!("группа {}", group.as_str()),
    };
    let unit = match query.currency {
        Currency::Rub => "₽",
        Currency::Usd => "USD",
        Currency::Eur => "EUR",
        Currency::Cny => "CNY",
        Currency::Usdt => "USDT",
    };
    let mut text = format!(
        "{meaning}\nЭмитент {}, {standard}, {perimeter}. Учтены только публикации источника {} по состоянию на {}.\nВыбранный год {}",
        query.issuer.as_str(), query.source.as_str(), moment(query.cutoff), describe(year, current, unit)
    );
    let base = match view {
        View::Amount => None,
        View::ChangePercent => {
            // Наличие выбранного года гарантирует наличие первой строки.
            let first = &growth.years[0];
            let base = series.point(first);
            text.push_str(&format!(
                "\nБазовый год {}\n{}",
                describe(first, base, unit),
                change(current, base, query.rounding, unit)
            ));
            Some(base)
        }
    };
    Ok(Explanation {
        text,
        current,
        base,
    })
}

fn moment(value: Moment) -> String {
    let (h, m, s, ns) = value.local_time();
    let fraction = if ns == 0 {
        String::new()
    } else {
        format!(".{ns:09}")
    };
    let offset = value.offset_minutes();
    let sign = if offset < 0 { '-' } else { '+' };
    let minutes = offset.unsigned_abs();
    format!(
        "{} {h:02}:{m:02}:{s:02}{fraction} {sign}{:02}:{:02}",
        value.local_date(),
        minutes / 60,
        minutes % 60
    )
}

fn describe(year: &GrowthYear<'_>, point: &GrowthPoint<'_>, unit: &str) -> String {
    let (start, end) = year.period.bounds();
    let amount = match &point.amount {
        Ok(money) => format!("{} {unit}", money.amount),
        Err(AmountError::Revision(error)) => format!("нет суммы в {unit}, {error}"),
        Err(AmountError::Unknown) => format!("сумма в {unit} неизвестна"),
        Err(AmountError::NotApplicable) => "показатель неприменим".to_owned(),
        Err(AmountError::Conversion(error)) => format!("ошибка приведения к {unit}, {error}"),
    };
    let mut text = format!("{start} — {end}. {amount}.");
    if let Some(fact) = point.fact {
        let publication = fact.publication();
        let published = match publication.published_at {
            PublicationTime::Date(date) => format!("{date} (время неизвестно)"),
            PublicationTime::Moment(value) => moment(value),
        };
        let line = fact.line();
        let form = match line.form() {
            StatementForm::IncomeStatement => "Отчёт о прибылях и убытках",
            StatementForm::BalanceSheet => "Баланс",
            StatementForm::CashFlowStatement => "Отчёт о движении денежных средств",
            StatementForm::Notes => "Примечания",
            StatementForm::PressRelease => "Пресс-релиз",
        };
        let page = line
            .page()
            .map(|n| format!(", стр. {n}"))
            .unwrap_or_default();
        let column = match line.column_role() {
            ColumnRole::Current => "текущая",
            ColumnRole::Comparative => "сравнительная",
        };
        text.push_str(&format!(
            "\n{form}{page}, строка «{}», {column} колонка.\nОпубликовано {published}, редакция {}. {}",
            line.locator(), publication.revision.as_str(), line.document_url()
        ));
        if let StatementValue::Published(number) = fact.value() {
            text.push_str(&format!(
                "\nВ таблице {number} × {} {unit}.",
                fact.multiplier()
            ));
        }
    }
    text
}

fn change(
    current: &GrowthPoint<'_>,
    base: &GrowthPoint<'_>,
    rounding: Rounding,
    unit: &str,
) -> String {
    let precision = match rounding {
        Rounding::Exact => "Без округления, до 18 знаков после запятой.".to_owned(),
        Rounding::HalfAwayFromZero(n) => {
            format!("Задано знаков после запятой — {n}. При равном расстоянии округление от нуля.")
        }
    };
    let formula = format!(
        "Изменение к первому году в процентах — (сумма − база) × 100 / база. Суммы в {unit}."
    );
    let result = match (&current.amount, &base.amount, current.change_percent) {
        (Ok(current), Ok(base), percent @ (Ok(_) | Err(ChangeError::Calculation(_)))) => {
            let value = match percent {
                Ok(p) if p > Decimal::ZERO => format!("+{p}%"),
                Ok(p) => format!("{p}%").replace('-', "−"),
                Err(error) => unavailable(error),
            };
            format!(
                "({} − {}) × 100 / {} → {value}",
                current.amount, base.amount, base.amount
            )
        }
        (_, _, Err(error)) => unavailable(error),
        _ => "Суммы для подстановки отсутствуют.".to_owned(),
    };
    format!("{formula}\n{result}\n{precision}")
}

fn unavailable(error: ChangeError) -> String {
    let reason = match error {
        ChangeError::ZeroBase => "база равна нулю, деление невозможно",
        ChangeError::NegativeBase => "база отрицательная, сравнение требует положительной базы",
        ChangeError::MissingBase => "нет суммы за базовый год",
        ChangeError::MissingCurrent => "нет суммы за выбранный год",
        ChangeError::Calculation(error) => {
            return format!("Процент недоступен. Ошибка расчёта — {error}.")
        }
    };
    format!("Процент недоступен, {reason}.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::growth::{annual_growth, GrowthQuery};
    use brokerist_domain::{
        instruments::{IssuerId, ProviderKey},
        provenance::{Date, SourceId},
        statements::{
            FactKey, Metric, PeriodKind, ReportingInterval, StatementFact, StatementLine,
            StatementPeriod, StatementPublication,
        },
        values::ValueError,
    };
    use std::num::NonZeroU32;

    fn periods() -> [ReportingInterval; 3] {
        [2023, 2024, 2025].map(|year| {
            ReportingInterval::new(
                PeriodKind::Year,
                Date::new(year, 1, 1).unwrap(),
                Date::new(year, 12, 31).unwrap(),
            )
            .unwrap()
        })
    }

    fn query() -> GrowthQuery {
        GrowthQuery {
            issuer: IssuerId::new("demo").unwrap(),
            source: SourceId::new("disclosure").unwrap(),
            standard: AccountingStandard::Ifrs,
            perimeter: ReportingPerimeter::Separate,
            currency: Currency::Rub,
            cutoff: Moment::new("2026-03-20".parse().unwrap(), 12, 0, 0, 0, 180).unwrap(),
            rounding: Rounding::HalfAwayFromZero(2),
        }
    }

    fn fact(index: usize, metric: Metric, number: &str, scale: u64) -> StatementFact {
        let q = query();
        let year = periods()[index].bounds().0.components().0;
        let date = Date::new(year + 1, 3, 10).unwrap();
        let received_at = Moment::new(date, 15, 0, 0, 0, 180).unwrap();
        let published_at = if index == 0 {
            PublicationTime::Date(date)
        } else {
            PublicationTime::Moment(Moment::new(date, 9, 15, 0, 1, -30).unwrap())
        };
        let line = StatementLine::new(
            StatementForm::IncomeStatement,
            format!("https://example.invalid/{year}.pdf"),
            NonZeroU32::new(4),
            if metric == Metric::Revenue {
                "2110"
            } else {
                "2400"
            },
            ColumnRole::Current,
        )
        .unwrap();
        StatementFact::new(
            FactKey {
                issuer: q.issuer,
                metric,
                standard: q.standard,
                perimeter: q.perimeter,
                currency: q.currency,
                period: StatementPeriod::Over(periods()[index]),
            },
            match number {
                "?" => StatementValue::Unknown,
                "—" => StatementValue::NotApplicable,
                _ => StatementValue::Published(number.parse().unwrap()),
            },
            scale,
            StatementPublication {
                revision: ProviderKey::new(q.source, format!("{year}-v1")).unwrap(),
                published_at,
                received_at,
            },
            line,
        )
        .unwrap()
    }

    #[test]
    fn explains_revenue_and_profit_with_both_publications() {
        let facts = [
            fact(2, Metric::Revenue, "150", 1_000_000),
            fact(0, Metric::Revenue, "100", 1_000_000),
            fact(0, Metric::NetIncome, "10", 1_000_000),
            fact(1, Metric::NetIncome, "8", 1_000_000),
        ];
        let growth = annual_growth(&facts, query(), &periods()).unwrap();
        let revenue = explain(&growth, 2, Series::Revenue, View::ChangePercent).unwrap();
        assert!(std::ptr::eq(revenue.current.fact.unwrap(), &facts[0]));
        assert!(std::ptr::eq(revenue.base.unwrap().fact.unwrap(), &facts[1]));
        for expected in [
            "Выручка",
            "МСФО",
            "disclosure",
            "2026-03-20 12:00:00 +03:00",
            "2025-01-01 — 2025-12-31",
            "2023-01-01 — 2023-12-31",
            "2024-03-10 (время неизвестно)",
            "2026-03-10 09:15:00.000000001 -00:30",
            "2023-v1",
            "2025-v1",
            "https://example.invalid/2023.pdf",
            "https://example.invalid/2025.pdf",
            "(150000000 − 100000000) × 100 / 100000000 → +50%",
        ] {
            assert!(revenue.text.contains(expected), "{}", revenue.text);
        }
        let profit = explain(&growth, 1, Series::NetIncome, View::ChangePercent).unwrap();
        assert!(profit.text.contains("Чистая прибыль"));
        assert!(profit
            .text
            .contains("(8000000 − 10000000) × 100 / 10000000 → −20%"));
        assert!(std::ptr::eq(profit.base.unwrap().fact.unwrap(), &facts[2]));
        let first = explain(&growth, 0, Series::NetIncome, View::ChangePercent).unwrap();
        assert!(first.text.contains("→ 0%"));
        assert!(std::ptr::eq(first.current, first.base.unwrap()));
    }

    #[test]
    fn amount_shows_only_its_own_line_and_units() {
        let facts = [fact(1, Metric::NetIncome, "-8.2", 1_000_000)];
        let growth = annual_growth(&facts, query(), &periods()).unwrap();
        let point = explain(&growth, 1, Series::NetIncome, View::Amount).unwrap();
        assert!(point.base.is_none());
        assert!(point
            .text
            .contains("стр. 4, строка «2400», текущая колонка"));
        assert!(point.text.contains("-8.2 × 1000000 ₽"));
        assert!(point.text.contains("-8200000 ₽"));
        assert!(!point.text.contains("база"));
        assert!(!point.text.contains('%'));
    }

    #[test]
    fn respects_scales_precision_and_calculation_errors() {
        let facts = [
            fact(0, Metric::Revenue, "3", 1_000_000),
            fact(1, Metric::Revenue, "4000", 1_000),
        ];
        let mut q = query();
        q.rounding = Rounding::HalfAwayFromZero(3);
        let rounded = annual_growth(&facts, q.clone(), &periods()).unwrap();
        let point = explain(&rounded, 1, Series::Revenue, View::ChangePercent).unwrap();
        assert!(point
            .text
            .contains("(4000000 − 3000000) × 100 / 3000000 → +33.333%"));
        q.rounding = Rounding::Exact;
        let exact = annual_growth(&facts, q, &periods()).unwrap();
        let absent = explain(&exact, 1, Series::Revenue, View::ChangePercent).unwrap();
        assert!(absent.text.contains(&ValueError::PrecisionLoss.to_string()));
        assert!(absent.text.contains("4000 × 1000 ₽"));
        assert!(!absent.text.contains("33.333"));
    }

    #[test]
    fn distinguishes_unusable_bases_and_preserves_current_amount() {
        for (number, reason) in [
            ("0", "база равна нулю"),
            ("-1", "база отрицательная"),
            ("?", "сумма в ₽ неизвестна"),
            ("—", "показатель неприменим"),
        ] {
            let facts = [
                fact(0, Metric::Revenue, number, 1),
                fact(1, Metric::Revenue, "1", 1),
            ];
            let growth = annual_growth(&facts, query(), &periods()).unwrap();
            let point = explain(&growth, 1, Series::Revenue, View::ChangePercent).unwrap();
            assert!(point.text.contains(reason));
            assert!(point.text.contains("Процент недоступен"));
            assert!(point.text.contains("1 ₽"));
            assert!(point.base.unwrap().fact.is_some());
            assert!(!point.text.contains('→'));
        }
    }

    #[test]
    fn missing_report_is_a_gap_not_an_unknown_index() {
        let facts = [fact(0, Metric::Revenue, "100", 1)];
        let growth = annual_growth(&facts, query(), &periods()).unwrap();
        let point = explain(&growth, 2, Series::Revenue, View::ChangePercent).unwrap();
        assert!(point.text.contains("нет суммы за выбранный год"));
        assert!(point.text.contains("факт с запрошенным ключом отсутствует"));
        assert!(point.current.fact.is_none());
        assert!(point.base.unwrap().fact.is_some());
        let missing = explain(&growth, 2, Series::NetIncome, View::ChangePercent).unwrap();
        assert!(missing.text.contains("нет суммы за базовый год"));
        assert!(missing.base.unwrap().fact.is_none());
        let error = explain(&growth, 3, Series::NetIncome, View::Amount).unwrap_err();
        assert_eq!(error, UnknownPoint { index: 3, years: 3 });
        assert!(error.to_string().contains("индексом 3"));
    }
}
