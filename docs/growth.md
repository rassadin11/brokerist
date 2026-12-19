# Динамика выручки и чистой прибыли

[`brokerist_analytics::growth::annual_growth(&facts, query, &periods)`](../crates/analytics/src/growth.rs) возвращает `Result<AnnualGrowth<'_>, CalendarError>`. Расчёт выполняется без сети и системных часов. Ссылки в результате заимствуются из среза [фактов отчётности](statements.md).

## Выбор данных

- В `GrowthQuery` вызывающий код задаёт один источник `source`, эмитента `issuer`, стандарт `standard`, периметр `perimeter`, валюту `currency`, включённый момент среза `cutoff` и округление процентов `rounding`. Календарь дат раскрытия задаётся смещением среза. Для среза за день используй последний момент суток, как в примере.
- Передай срез `ReportingInterval` от раннего года к позднему. Включи все финансовые годы диапазона, даже если отчёта за год нет. Начало каждого следующего интервала должно идти сразу за включённой датой окончания предыдущего. Адаптер подтверждает вид `Year`, длительность и даты по финансовому календарю эмитента. Допустимы годы, отличающиеся от календарных.
- Факты принимаются в произвольном порядке. По каждому интервалу и каждому из показателей `Revenue` и `NetIncome` строится точный `FactKey` с общими условиями запроса и обеими датами. Применяется [выбор редакции T012](revisions.md) в рамках заданного источника. Прибыль, относимая к владельцам материнской компании, имеет другой ключ. Нет подстановки иных валют, источников, периодов или стандартов. Если есть только несовместимые отчёты, точка получит `Revision(NoMatchingFact)`.
- Ошибка всего запроса возможна при пустом календаре (`Empty`), ином виде интервала (`NotAnnual(i)`), пропуске интервала, нарушении порядка или пересечении (`Discontinuous(i)`). Индекс начинается с нуля. Пустой срез фактов допустим.

## Результат и единицы

`AnnualGrowth.query` хранит условия среза. В `years` для каждого года есть `GrowthYear` с полями `period`, `revenue` и `net_income`. У каждого показателя есть своя точка `GrowthPoint`.

| Поле | Что содержит |
| --- | --- |
| `fact` | `Option<&StatementFact>`. Ссылка на выбранную редакцию, включая исходное число, множитель, публикацию и строку. Сохраняется при отсутствии числа или переполнении. |
| `amount` | `Result<Money, AmountError>`. Число из таблицы умножается на множитель без округления. Шаг 10⁻¹⁸ единицы валюты, для RUB результат в рублях. |
| `change_percent` | `Result<Decimal, ChangeError>`. Изменение в процентах по формуле `(сумма − база) × 100 / база`. Число 20 означает +20 %. |

База каждого показателя берётся из `years[0]`. Для положительной базы начальная точка даёт 0 %. Последующие нули и убытки допустимы. [Метод Money::change_percent](values.md) округляет только итог. `Rounding::Exact` требует точности до 18 знаков включительно. `HalfAwayFromZero(n)` округляет до ближайшего с 0–18 знаками, на середине от нуля.

| Причина | Как читать результат |
| --- | --- |
| `AmountError::Revision(error)` | Нет выбранного факта. Вложенная ошибка T012 различает отсутствие ключа, будущую публикацию, неопределённое время или порядок и конфликт редакции. |
| `Unknown`, `NotApplicable`, `Conversion(error)` | В выбранной редакции число неизвестно, показатель неприменим или приведение масштаба завершилось ошибкой. |
| `ChangeError::MissingBase`, `ZeroBase`, `NegativeBase` | Для всего ряда отсутствует процентная линия. Подробность первой ошибки хранит `amount` базовой точки. Другой ряд рассчитывается независимо. |
| `MissingCurrent`, `Calculation(error)` | При пригодной базе в данном году нет суммы либо расчёт процента дал ошибку, например переполнение или недопустимую точность. |

Для объяснения T017 используй готовые `amount` и `change_percent` текущей точки, а также `amount` той же метрики из первой строки. У обеих точек через `fact` доступны `value()`, `multiplier()`, `publication()` и `line()`. Пропуски не заполняются, база не переносится.

## Автономный пример

Вымышленные отчёты за три года содержат суммы в миллионах рублей. Срез включает весь день 20 марта 2026 года по московскому времени.

```rust
use brokerist_analytics::growth::{annual_growth, GrowthQuery};
use brokerist_domain::instruments::{IssuerId, ProviderKey};
use brokerist_domain::provenance::{Date, Moment, PublicationTime, SourceId};
use brokerist_domain::statements::{
    AccountingStandard, ColumnRole, ConsolidationScope, FactKey, Metric, PeriodKind,
    ReportingInterval, ReportingPerimeter, StatementFact, StatementForm, StatementLine,
    StatementPeriod, StatementPublication, StatementValue,
};
use brokerist_domain::values::{Currency, Rounding};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let query = GrowthQuery {
        source: SourceId::new("demo-statements")?,
        issuer: IssuerId::new("demo-issuer")?,
        standard: AccountingStandard::Ifrs,
        perimeter: ReportingPerimeter::Consolidated(ConsolidationScope::new("demo-group")?),
        currency: Currency::Rub,
        cutoff: Moment::new(Date::new(2026, 3, 20)?, 23, 59, 59, 999_999_999, 180)?,
        rounding: Rounding::HalfAwayFromZero(2),
    };
    let mut periods = Vec::new();
    let mut facts = Vec::new();
    for (year, revenue, profit) in [(2023, "100", "10"), (2024, "120", "8"), (2025, "150", "12")] {
        let period = ReportingInterval::new(
            PeriodKind::Year, Date::new(year, 1, 1)?, Date::new(year, 12, 31)?,
        )?;
        periods.push(period);
        let date = Date::new(year + 1, 3, 20)?;
        let publication = StatementPublication {
            revision: ProviderKey::new(query.source.clone(), format!("{year}-v1"))?,
            published_at: PublicationTime::Date(date),
            received_at: Moment::new(date, 15, 0, 0, 0, 180)?,
        };
        for (metric, value) in [(Metric::Revenue, revenue), (Metric::NetIncome, profit)] {
            let line = StatementLine::new(
                StatementForm::IncomeStatement, format!("https://example.invalid/{year}.pdf"),
                None, format!("{metric:?}, {year}"), ColumnRole::Current,
            )?;
            let key = FactKey {
                issuer: query.issuer.clone(), metric, standard: query.standard,
                perimeter: query.perimeter.clone(), currency: query.currency,
                period: StatementPeriod::Over(period),
            };
            facts.push(StatementFact::new(
                key, StatementValue::Published(value.parse()?), 1_000_000, publication.clone(), line,
            )?);
        }
    }

    let result = annual_growth(&facts, query, &periods)?;
    assert_eq!(result.years.len(), 3);
    for (i, row) in result.years.iter().enumerate() {
        for (point, expected) in [
            (&row.revenue, ["0", "20", "50"][i]),
            (&row.net_income, ["0", "-20", "20"][i]),
        ] {
            assert_eq!(point.change_percent, Ok(expected.parse()?));
            println!("{} | {} ₽ | {} % | {}", row.period.bounds().1,
                point.amount.as_ref().unwrap().amount, point.change_percent.unwrap(),
                point.fact.unwrap().line().document_url());
        }
    }
    Ok(())
}
```
