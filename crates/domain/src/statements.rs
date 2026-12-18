//! Опубликованные финансовые факты, исходные единицы и сопоставимость рядов.

use std::{error::Error, fmt, num::NonZeroU32};

use crate::{
    instruments::{IssuerId, ProviderKey},
    provenance::{Date, Moment, PublicationTime},
    values::{Currency, Decimal, Money, ValueError},
};

/// Ошибка в структуре факта.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StatementError {
    ReversedPeriod,
    PeriodDoesNotMatchMetric,
    EmptyConsolidationScope,
    EmptyMethodology,
    ZeroMultiplier,
    EmptyDocumentUrl,
    EmptyLineLocator,
}

impl fmt::Display for StatementError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::ReversedPeriod => "начало периода позже окончания",
            Self::PeriodDoesNotMatchMetric => "временной вид не соответствует показателю",
            Self::EmptyConsolidationScope => "пустой идентификатор периметра консолидации",
            Self::EmptyMethodology => "пустая методика показателя",
            Self::ZeroMultiplier => "множитель отчётной единицы равен нулю",
            Self::EmptyDocumentUrl => "пустая ссылка на документ",
            Self::EmptyLineLocator => "пустой указатель строки отчёта",
        })
    }
}

impl Error for StatementError {}

/// Устойчивая методика опубликованного нестандартизованного показателя.
/// Равенство учитывает полную строку, включая регистр.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Methodology(String);

impl Methodology {
    /// Сохраняет уточнённую формулу или описание состава показателя.
    ///
    /// # Errors
    ///
    /// Возвращает [`StatementError::EmptyMethodology`] для пробельной или пустой строки.
    pub fn new(definition: impl Into<String>) -> Result<Self, StatementError> {
        let definition = definition.into();
        if definition.trim().is_empty() {
            return Err(StatementError::EmptyMethodology);
        }
        Ok(Self(definition))
    }

    /// Возвращает сохранённое описание методики.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Смысл денежного показателя. Признак методики участвует в равенстве.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum Metric {
    Revenue,
    CostOfSales,
    GrossProfit,
    /// Чистая прибыль или убыток за период, включая неконтролирующие доли в группе.
    NetIncome,
    /// Прибыль, относимая к владельцам материнской компании.
    NetIncomeAttributableToOwners,
    Ebitda(Methodology),
    TotalAssets,
    Equity,
    Debt(Methodology),
    CashAndCashEquivalents,
    NetDebt(Methodology),
    OperatingCashFlow,
    Capex(Methodology),
    FreeCashFlow(Methodology),
    NetInterestIncome,
    NetFeeAndCommissionIncome,
}

impl Metric {
    /// Определяет, относится ли показатель к состоянию на дату.
    pub fn is_at_date(&self) -> bool {
        matches!(
            self,
            Self::TotalAssets
                | Self::Equity
                | Self::Debt(_)
                | Self::CashAndCashEquivalents
                | Self::NetDebt(_)
        )
    }
}

/// Стандарт бухгалтерской отчётности.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum AccountingStandard {
    Ifrs,
    Ras,
}

/// Проверенный периметр консолидации в области эмитента.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ConsolidationScope(String);

impl ConsolidationScope {
    /// Сохраняет устойчивый идентификатор дословно. Сравнение учитывает регистр.
    ///
    /// # Errors
    ///
    /// Возвращает [`StatementError::EmptyConsolidationScope`] для пробельной или пустой строки.
    pub fn new(id: impl Into<String>) -> Result<Self, StatementError> {
        let id = id.into();
        if id.trim().is_empty() {
            return Err(StatementError::EmptyConsolidationScope);
        }
        Ok(Self(id))
    }

    /// Возвращает сохранённый идентификатор периметра.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Охват отчётности, отдельное юридическое лицо либо определённая группа.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum ReportingPerimeter {
    Separate,
    Consolidated(ConsolidationScope),
}

/// Продолжительность накопительной колонки с начала финансового года.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CumulativePeriod {
    ThreeMonths,
    SixMonths,
    NineMonths,
}

/// Вид отчётного интервала по финансовому календарю эмитента.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum PeriodKind {
    Quarter,
    YearToDate(CumulativePeriod),
    Year,
    TrailingTwelveMonths,
}

/// Отчётный интервал с включёнными начальной и конечной датами.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ReportingInterval {
    kind: PeriodKind,
    start: Date,
    end: Date,
}

impl ReportingInterval {
    /// Сохраняет вид и включённые даты колонки. Вид подтверждает вызывающий код
    /// по отчёту и финансовому календарю эмитента.
    ///
    /// # Errors
    ///
    /// Возвращает [`StatementError::ReversedPeriod`], если начало позже окончания.
    pub fn new(kind: PeriodKind, start: Date, end: Date) -> Result<Self, StatementError> {
        if start > end {
            return Err(StatementError::ReversedPeriod);
        }
        Ok(Self { kind, start, end })
    }

    /// Возвращает вид интервала из отчётности.
    pub fn kind(self) -> PeriodKind {
        self.kind
    }

    /// Возвращает пару дат в порядке (начало, окончание), обе даты включены.
    pub fn bounds(self) -> (Date, Date) {
        (self.start, self.end)
    }
}

/// Дата состояния для баланса либо интервал для показателя за период.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum StatementPeriod {
    At(Date),
    Over(ReportingInterval),
}

/// Одна конкретная строка сопоставимого смысла за заданный период или на дату.
/// Равенство включает точные даты и валюту, подходит для группировки редакций.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct FactKey {
    pub issuer: IssuerId,
    pub metric: Metric,
    pub standard: AccountingStandard,
    pub perimeter: ReportingPerimeter,
    pub period: StatementPeriod,
    pub currency: Currency,
}

/// Первая несовместимая характеристика пары ключей.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Incompatibility {
    Issuer,
    Metric,
    Standard,
    Perimeter,
    Currency,
    PeriodKind,
}

impl fmt::Display for Incompatibility {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Issuer => "разные эмитенты",
            Self::Metric => "разные показатели или методики",
            Self::Standard => "разные стандарты отчётности",
            Self::Perimeter => "разные периметры отчётности",
            Self::Currency => "разные валюты",
            Self::PeriodKind => "разные виды отчётного периода",
        })
    }
}

impl Error for Incompatibility {}

impl FactKey {
    /// Проверяет общие характеристики одного ряда. Границы интервалов и даты
    /// состояния могут различаться, чтобы ряд мог охватывать несколько периодов.
    /// Для выбора редакции используй полное равенство ключей. Для числовых
    /// сравнений сначала приведи обе суммы к единицам валюты.
    ///
    /// # Errors
    ///
    /// Причины проверяются по порядку [`Incompatibility`], от эмитента до вида периода.
    pub fn check_comparable(&self, other: &Self) -> Result<(), Incompatibility> {
        if self.issuer != other.issuer {
            return Err(Incompatibility::Issuer);
        }
        if self.metric != other.metric {
            return Err(Incompatibility::Metric);
        }
        if self.standard != other.standard {
            return Err(Incompatibility::Standard);
        }
        if self.perimeter != other.perimeter {
            return Err(Incompatibility::Perimeter);
        }
        if self.currency != other.currency {
            return Err(Incompatibility::Currency);
        }
        match (self.period, other.period) {
            (StatementPeriod::At(_), StatementPeriod::At(_)) => Ok(()),
            (StatementPeriod::Over(left), StatementPeriod::Over(right))
                if left.kind() == right.kind() =>
            {
                Ok(())
            }
            _ => Err(Incompatibility::PeriodKind),
        }
    }
}

/// Форма, из которой извлечена строка. Уточнение формы хранится в её указателе.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StatementForm {
    IncomeStatement,
    BalanceSheet,
    CashFlowStatement,
    Notes,
    PressRelease,
}

/// Роль колонки в документе. Сравнительная колонка может повторять прежнее число
/// или содержать пересмотр, который определяется отдельно.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ColumnRole {
    Current,
    Comparative,
}

/// Указатель для воспроизведения извлечения и объяснения показателя.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatementLine {
    form: StatementForm,
    document_url: String,
    page: Option<NonZeroU32>,
    locator: String,
    column_role: ColumnRole,
}

impl StatementLine {
    /// Сохраняет ссылку, номер страницы от 1 при наличии и дословный указатель
    /// строки и колонки (либо эквивалентный устойчивый указатель).
    ///
    /// # Errors
    ///
    /// Возвращает [`StatementError::EmptyDocumentUrl`] или
    /// [`StatementError::EmptyLineLocator`] для пустой или пробельной строки.
    pub fn new(
        form: StatementForm,
        document_url: impl Into<String>,
        page: Option<NonZeroU32>,
        locator: impl Into<String>,
        column_role: ColumnRole,
    ) -> Result<Self, StatementError> {
        let document_url = document_url.into();
        let locator = locator.into();
        if document_url.trim().is_empty() {
            return Err(StatementError::EmptyDocumentUrl);
        }
        if locator.trim().is_empty() {
            return Err(StatementError::EmptyLineLocator);
        }
        Ok(Self {
            form,
            document_url,
            page,
            locator,
            column_role,
        })
    }

    /// Возвращает форму отчётности.
    pub fn form(&self) -> StatementForm {
        self.form
    }

    /// Возвращает сохранённую ссылку на документ.
    pub fn document_url(&self) -> &str {
        &self.document_url
    }

    /// Возвращает номер страницы от 1, если он известен.
    pub fn page(&self) -> Option<NonZeroU32> {
        self.page
    }

    /// Возвращает сохранённый указатель строки и колонки.
    pub fn locator(&self) -> &str {
        &self.locator
    }

    /// Возвращает признак текущей или сравнительной колонки.
    pub fn column_role(&self) -> ColumnRole {
        self.column_role
    }
}

/// Раскрытие с идентификатором редакции в области источника. Дата или момент
/// публикации отделены от момента получения. Идентификатор редакции непрозрачен.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatementPublication {
    pub revision: ProviderKey,
    pub published_at: PublicationTime,
    pub received_at: Moment,
}

/// Состояние денежного показателя в опубликованной форме.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StatementValue<T> {
    /// Число из публикации, включая явный ноль и отрицательную сумму.
    Published(T),
    /// Показатель применим, число неизвестно или скрыто.
    Unknown,
    /// Показатель неприменим к данному виду отчётности.
    NotApplicable,
}

/// Один факт с исходным числом и положительным целым множителем таблицы.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatementFact {
    key: FactKey,
    value: StatementValue<Decimal>,
    multiplier: u64,
    publication: StatementPublication,
    line: StatementLine,
}

impl StatementFact {
    /// Сохраняет знаковое число с точностью [`Decimal`] в исходном масштабе.
    /// Множитель указывает число единиц валюты в единице таблицы, например
    /// 1_000 для тысяч или 1_000_000 для миллионов.
    ///
    /// # Errors
    ///
    /// Возвращает [`StatementError::ZeroMultiplier`] для нулевого множителя
    /// и [`StatementError::PeriodDoesNotMatchMetric`] при несовместимости даты
    /// состояния или интервала с показателем.
    pub fn new(
        key: FactKey,
        value: StatementValue<Decimal>,
        multiplier: u64,
        publication: StatementPublication,
        line: StatementLine,
    ) -> Result<Self, StatementError> {
        if multiplier == 0 {
            return Err(StatementError::ZeroMultiplier);
        }
        if key.metric.is_at_date() != matches!(key.period, StatementPeriod::At(_)) {
            return Err(StatementError::PeriodDoesNotMatchMetric);
        }
        Ok(Self {
            key,
            value,
            multiplier,
            publication,
            line,
        })
    }

    /// Возвращает точный ключ показателя.
    pub fn key(&self) -> &FactKey {
        &self.key
    }

    /// Возвращает состояние и число в исходных единицах таблицы.
    pub fn value(&self) -> StatementValue<Decimal> {
        self.value
    }

    /// Возвращает положительный целый множитель таблицы.
    pub fn multiplier(&self) -> u64 {
        self.multiplier
    }

    /// Возвращает сведения о редакции, раскрытии и получении.
    pub fn publication(&self) -> &StatementPublication {
        &self.publication
    }

    /// Возвращает указатель на исходную строку.
    pub fn line(&self) -> &StatementLine {
        &self.line
    }

    /// Явно приводит известное число к единицам исходной валюты без округления.
    /// Для отсутствующего или неприменимого числа сохраняет его состояние.
    ///
    /// # Errors
    ///
    /// Возвращает [`ValueError::Overflow`], если результат вне диапазона [`Decimal`].
    pub fn amount_in_currency_units(&self) -> Result<StatementValue<Money>, ValueError> {
        match self.value {
            StatementValue::Published(amount) => {
                let money = Money {
                    amount,
                    currency: self.key.currency,
                };
                let factor = self.multiplier.to_string().parse()?;
                Ok(StatementValue::Published(money.checked_mul(factor)?))
            }
            StatementValue::Unknown => Ok(StatementValue::Unknown),
            StatementValue::NotApplicable => Ok(StatementValue::NotApplicable),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provenance::SourceId;

    fn date(value: &str) -> Date {
        value.parse().unwrap()
    }

    fn period(kind: PeriodKind, start: &str, end: &str) -> StatementPeriod {
        StatementPeriod::Over(ReportingInterval::new(kind, date(start), date(end)).unwrap())
    }

    fn revenue_key() -> FactKey {
        FactKey {
            issuer: IssuerId::new("demo-issuer").unwrap(),
            metric: Metric::Revenue,
            standard: AccountingStandard::Ifrs,
            perimeter: ReportingPerimeter::Consolidated(ConsolidationScope::new("group").unwrap()),
            period: period(PeriodKind::Year, "2031-01-01", "2031-12-31"),
            currency: Currency::Rub,
        }
    }

    fn publication() -> StatementPublication {
        let revision =
            ProviderKey::new(SourceId::new("demo-disclosure").unwrap(), "demo-2031-v1").unwrap();
        StatementPublication {
            revision,
            published_at: PublicationTime::Date(date("2032-03-10")),
            received_at: Moment::new(date("2032-03-11"), 12, 0, 0, 0, 0).unwrap(),
        }
    }

    fn line() -> StatementLine {
        StatementLine::new(
            StatementForm::IncomeStatement,
            "https://disclosure.example.invalid/demo-2031.pdf",
            NonZeroU32::new(8),
            "Строка, колонка 2031",
            ColumnRole::Current,
        )
        .unwrap()
    }

    fn fact(
        key: FactKey,
        value: StatementValue<Decimal>,
        multiplier: u64,
    ) -> Result<StatementFact, StatementError> {
        StatementFact::new(key, value, multiplier, publication(), line())
    }

    #[test]
    fn converts_millions_and_thousands_without_changing_originals() {
        let millions = fact(
            revenue_key(),
            StatementValue::Published("100".parse().unwrap()),
            1_000_000,
        )
        .unwrap();
        let thousands = fact(
            revenue_key(),
            StatementValue::Published("100000".parse().unwrap()),
            1_000,
        )
        .unwrap();
        assert_eq!(millions.key().check_comparable(thousands.key()), Ok(()));
        assert_ne!(millions.value(), thousands.value());
        assert_eq!(millions.multiplier(), 1_000_000);
        assert_eq!(thousands.multiplier(), 1_000);
        let expected = Ok(StatementValue::Published(Money {
            amount: "100000000".parse().unwrap(),
            currency: Currency::Rub,
        }));
        assert_eq!(millions.amount_in_currency_units(), expected);
        assert_eq!(thousands.amount_in_currency_units(), expected);
    }

    #[test]
    fn keeps_loss_zero_and_unknown_profit_distinct() {
        let key = FactKey {
            metric: Metric::NetIncome,
            ..revenue_key()
        };
        let loss = fact(
            key.clone(),
            StatementValue::Published("-1.25".parse().unwrap()),
            1_000_000_000,
        )
        .unwrap();
        let zero = fact(
            key.clone(),
            StatementValue::Published(Decimal::ZERO),
            1_000_000,
        )
        .unwrap();
        let unknown = fact(key, StatementValue::Unknown, 1_000_000).unwrap();
        assert_eq!(
            loss.amount_in_currency_units(),
            Ok(StatementValue::Published(Money {
                amount: "-1250000000".parse().unwrap(),
                currency: Currency::Rub,
            }))
        );
        assert_eq!(
            zero.amount_in_currency_units(),
            Ok(StatementValue::Published(Money {
                amount: Decimal::ZERO,
                currency: Currency::Rub,
            }))
        );
        assert_eq!(
            unknown.amount_in_currency_units(),
            Ok(StatementValue::Unknown)
        );
    }

    #[test]
    fn reports_invalid_multiplier_and_normalization_overflow() {
        let amount = StatementValue::Published("170141183460469231731".parse().unwrap());
        assert_eq!(
            fact(revenue_key(), amount, 0),
            Err(StatementError::ZeroMultiplier)
        );
        let overflowing = fact(revenue_key(), amount, 10).unwrap();
        assert_eq!(
            overflowing.amount_in_currency_units(),
            Err(ValueError::Overflow)
        );
        assert_eq!(overflowing.value(), amount);

        let fraction = fact(
            revenue_key(),
            StatementValue::Published("0.000000000000000001".parse().unwrap()),
            u64::MAX,
        )
        .unwrap();
        assert_eq!(
            fraction.amount_in_currency_units(),
            Ok(StatementValue::Published(Money {
                amount: "18.446744073709551615".parse().unwrap(),
                currency: Currency::Rub,
            }))
        );
    }

    #[test]
    fn rejects_reversed_period_and_dates_in_incompatible_metrics() {
        let start = date("2031-10-01");
        let end = date("2031-12-31");
        assert_eq!(
            ReportingInterval::new(PeriodKind::Quarter, end, start),
            Err(StatementError::ReversedPeriod)
        );
        assert_eq!(
            ReportingInterval::new(PeriodKind::Quarter, start, end)
                .unwrap()
                .bounds(),
            (start, end)
        );
        let revenue = revenue_key();
        let assets = FactKey {
            metric: Metric::TotalAssets,
            period: StatementPeriod::At(end),
            ..revenue.clone()
        };
        assert!(fact(assets.clone(), StatementValue::Unknown, 1).is_ok());
        assert_eq!(
            fact(
                FactKey {
                    period: revenue.period,
                    ..assets
                },
                StatementValue::Unknown,
                1
            ),
            Err(StatementError::PeriodDoesNotMatchMetric)
        );
        assert_eq!(
            fact(
                FactKey {
                    period: StatementPeriod::At(end),
                    ..revenue
                },
                StatementValue::Unknown,
                1
            ),
            Err(StatementError::PeriodDoesNotMatchMetric)
        );
    }

    #[test]
    fn compares_years_of_one_series_but_distinguishes_revision_keys() {
        let earlier = revenue_key();
        let later = FactKey {
            period: period(PeriodKind::Year, "2032-01-01", "2032-12-31"),
            ..earlier.clone()
        };
        assert_eq!(earlier.check_comparable(&later), Ok(()));
        assert_ne!(earlier, later);
    }

    #[test]
    fn distinguishes_quarter_cumulative_periods_and_trailing_year() {
        let quarter = FactKey {
            period: period(PeriodKind::Quarter, "2031-07-01", "2031-09-30"),
            ..revenue_key()
        };
        let nine_months = FactKey {
            period: period(
                PeriodKind::YearToDate(CumulativePeriod::NineMonths),
                "2031-01-01",
                "2031-09-30",
            ),
            ..quarter.clone()
        };
        let six_months = FactKey {
            period: period(
                PeriodKind::YearToDate(CumulativePeriod::SixMonths),
                "2031-01-01",
                "2031-06-30",
            ),
            ..quarter.clone()
        };
        let trailing = FactKey {
            period: period(PeriodKind::TrailingTwelveMonths, "2031-01-01", "2031-12-31"),
            ..revenue_key()
        };
        for (left, right) in [
            (quarter, nine_months.clone()),
            (six_months, nine_months),
            (revenue_key(), trailing),
        ] {
            assert_eq!(
                left.check_comparable(&right),
                Err(Incompatibility::PeriodKind)
            );
        }
    }

    #[test]
    fn rejects_incompatible_issuers_standards_currencies_and_perimeters() {
        let original = revenue_key();
        for (other, reason) in [
            (
                FactKey {
                    issuer: IssuerId::new("other-issuer").unwrap(),
                    ..original.clone()
                },
                Incompatibility::Issuer,
            ),
            (
                FactKey {
                    standard: AccountingStandard::Ras,
                    ..original.clone()
                },
                Incompatibility::Standard,
            ),
            (
                FactKey {
                    currency: Currency::Usd,
                    ..original.clone()
                },
                Incompatibility::Currency,
            ),
            (
                FactKey {
                    perimeter: ReportingPerimeter::Separate,
                    ..original.clone()
                },
                Incompatibility::Perimeter,
            ),
            (
                FactKey {
                    perimeter: ReportingPerimeter::Consolidated(
                        ConsolidationScope::new("subgroup").unwrap(),
                    ),
                    ..original.clone()
                },
                Incompatibility::Perimeter,
            ),
        ] {
            assert_eq!(original.check_comparable(&other), Err(reason));
            assert_ne!(original, other);
        }
    }

    #[test]
    fn keeps_bank_metrics_and_nonstandard_methods_distinct() {
        let industrial_revenue = revenue_key();
        let interest = FactKey {
            metric: Metric::NetInterestIncome,
            ..industrial_revenue.clone()
        };
        assert_eq!(
            industrial_revenue.check_comparable(&interest),
            Err(Incompatibility::Metric)
        );
        let inapplicable = fact(industrial_revenue, StatementValue::NotApplicable, 1).unwrap();
        assert_eq!(
            inapplicable.amount_in_currency_units(),
            Ok(StatementValue::NotApplicable)
        );
        let gross_debt = FactKey {
            metric: Metric::Debt(Methodology::new("Займы и аренда").unwrap()),
            period: StatementPeriod::At(date("2031-12-31")),
            ..interest
        };
        let debt_without_leases = FactKey {
            metric: Metric::Debt(Methodology::new("Займы без аренды").unwrap()),
            ..gross_debt.clone()
        };
        assert_eq!(
            gross_debt.check_comparable(&debt_without_leases),
            Err(Incompatibility::Metric)
        );
    }

    #[test]
    fn keeps_publication_precision_revision_and_line_for_explanation() {
        let line = StatementLine::new(
            StatementForm::IncomeStatement,
            "https://disclosure.example.invalid/demo-2032.pdf",
            NonZeroU32::new(7),
            "Выручка, сравнительная колонка 2031",
            ColumnRole::Comparative,
        )
        .unwrap();
        let publication = StatementPublication {
            revision: ProviderKey::new(SourceId::new("demo-disclosure").unwrap(), "demo-2032-v1")
                .unwrap(),
            published_at: PublicationTime::Date(date("2033-03-10")),
            received_at: Moment::new(date("2033-03-12"), 12, 0, 0, 0, 0).unwrap(),
        };
        let entry = StatementFact::new(
            revenue_key(),
            StatementValue::Unknown,
            1_000,
            publication.clone(),
            line.clone(),
        )
        .unwrap();
        assert_eq!(entry.publication(), &publication);
        assert_eq!(entry.line(), &line);
        assert_eq!(entry.line().column_role(), ColumnRole::Comparative);
        assert_eq!(entry.key().period, revenue_key().period);
    }

    #[test]
    fn rejects_blank_identifiers_methodology_and_line_fields() {
        assert_eq!(
            ConsolidationScope::new(" "),
            Err(StatementError::EmptyConsolidationScope)
        );
        assert_eq!(
            Methodology::new("\t"),
            Err(StatementError::EmptyMethodology)
        );
        for (url, locator, expected) in [
            (" ", "Строка 20", StatementError::EmptyDocumentUrl),
            (
                "https://disclosure.example.invalid/demo.pdf",
                "\t",
                StatementError::EmptyLineLocator,
            ),
        ] {
            assert_eq!(
                StatementLine::new(
                    StatementForm::Notes,
                    url,
                    None,
                    locator,
                    ColumnRole::Current
                ),
                Err(expected)
            );
        }
    }
}
