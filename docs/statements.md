# Финансовый факт в отчётности

Модуль [`brokerist_domain::statements`](../crates/domain/src/statements.rs) хранит одну извлечённую строку финансовой отчётности. Эмитент задаётся через `IssuerId` из [каталога](instruments.md), даты и источник используют типы [происхождения наблюдений](provenance.md), деньги приводятся через [точные величины](values.md). Сохраняются исходная сумма, единица таблицы и сведения, достаточные для объяснения суммы без доступа к файлу. [Решения 003](decisions/003-data.md) и [004](decisions/004-market-history.md), [исследование отчётности](sources/reports/README.md).

## Пример

Две синтетические публикации раскрывают выручку за 2031 год в разных масштабах. В первой указаны 100 млн ₽, во второй 100 000 тыс. ₽. После приведения обе суммы равны 100 000 000 ₽. Во втором документе выручка взята из сравнительной колонки.

```rust
use brokerist_domain::instruments::{IssuerId, ProviderKey};
use brokerist_domain::provenance::{Date, Moment, PublicationTime, SourceId};
use brokerist_domain::statements::{
    AccountingStandard, ColumnRole, ConsolidationScope, FactKey, Metric, PeriodKind,
    ReportingInterval, ReportingPerimeter, StatementFact, StatementForm, StatementLine,
    StatementPeriod, StatementPublication, StatementValue,
};
use brokerist_domain::values::{Currency, Money};
use std::num::NonZeroU32;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = SourceId::new("demo-disclosure")?;
    let key = FactKey {
        issuer: IssuerId::new("demo-issuer")?,
        metric: Metric::Revenue,
        standard: AccountingStandard::Ifrs,
        perimeter: ReportingPerimeter::Consolidated(ConsolidationScope::new("demo-group")?),
        period: StatementPeriod::Over(ReportingInterval::new(
            PeriodKind::Year, "2031-01-01".parse()?, "2031-12-31".parse()?,
        )?),
        currency: Currency::Rub,
    };
    let make_fact = |id: &str, date: &str, number: &str, scale, column_role|
        -> Result<StatementFact, Box<dyn std::error::Error>> {
        let date: Date = date.parse()?;
        let locator = match column_role {
            ColumnRole::Current => "Выручка, текущая колонка 2031",
            ColumnRole::Comparative => "Выручка, сравнительная колонка 2031",
        };
        Ok(StatementFact::new(
            key.clone(),
            StatementValue::Published(number.parse()?),
            scale,
            StatementPublication {
                revision: ProviderKey::new(source.clone(), id)?,
                published_at: PublicationTime::Date(date),
                received_at: Moment::new(date, 15, 0, 0, 0, 0)?,
            },
            StatementLine::new(
                StatementForm::IncomeStatement,
                format!("https://disclosure.example.invalid/{id}.pdf"),
                NonZeroU32::new(8),
                locator,
                column_role,
            )?,
        )?)
    };

    let first = make_fact("demo-2031-v1", "2032-03-10", "100", 1_000_000, ColumnRole::Current)?;
    let second = make_fact("demo-2032-v1", "2033-03-20", "100000", 1_000, ColumnRole::Comparative)?;
    assert_eq!(first.key(), second.key());
    first.key().check_comparable(second.key())?;
    for fact in [&first, &second] {
        assert_eq!(
            fact.amount_in_currency_units()?,
            StatementValue::Published(Money { amount: "100000000".parse()?, currency: Currency::Rub }),
        );
        let StatementValue::Published(original) = fact.value() else {
            unreachable!("В обеих публикациях есть число");
        };
        println!(
            "{} | {} × {} ₽ | {:?} | {} | стр. {} | {}",
            fact.publication().revision.as_str(),
            original,
            fact.multiplier(),
            fact.publication().published_at,
            fact.line().document_url(),
            fact.line().page().unwrap(),
            fact.line().locator(),
        );
    }
    Ok(())
}
```

## Показатели и время

| Формы | Показатели | Временное основание |
| --- | --- | --- |
| Отчёт о прибылях и убытках, пояснения | `Revenue`, `CostOfSales`, `GrossProfit`, `NetIncome`, `NetIncomeAttributableToOwners`, `Ebitda` | `StatementPeriod::Over` |
| Баланс, пояснения | `TotalAssets`, `Equity`, `Debt`, `CashAndCashEquivalents`, `NetDebt` | `StatementPeriod::At(date)` |
| Отчёт о движении денег, пояснения | `OperatingCashFlow`, `Capex`, `FreeCashFlow` | `StatementPeriod::Over` |
| Банковские доходы | `NetInterestIncome`, `NetFeeAndCommissionIncome` | `StatementPeriod::Over` |

`Metric::is_at_date()` сообщает, должен ли факт относиться к дате состояния. `NetIncome` хранит прибыль или убыток за период. Прибыль, относимая к владельцам материнской компании, использует отдельный `NetIncomeAttributableToOwners`. Для банковской серии стандартная выручка нефинансовой компании может иметь состояние `NotApplicable`. Чистые процентные и комиссионные доходы имеют свои ключи. Для дивидендов по классам акций предназначена T013.

`Ebitda`, `Debt`, `NetDebt`, `Capex` и `FreeCashFlow` требуют `Methodology::new(definition)`. Передавай устойчивое описание состава или формулы, достаточное для различения методик. Одинаковая проверенная методика получает одинаковую строку. `as_str()` возвращает описание дословно. Знак сохраняется как в источнике, в том числе для расходов и убытка. Пересчёт производных показателей выполняется отдельно.

`ReportingInterval::new(kind, start, end)` принимает две включённые даты в порядке от начала к окончанию. Обратный интервал даёт `ReversedPeriod`. `bounds()` возвращает даты в том же порядке, `kind()` возвращает вид. Варианты `PeriodKind` описывают самостоятельный квартал, накопительный итог с начала финансового года за три, шесть или девять месяцев, финансовый год и последние двенадцать месяцев. Вид колонки и даты адаптер подтверждает по финансовому календарю и публикации. API проверяет порядок дат и соответствие вида «на дату» или «за период» показателю. Границы используются дословно, в том числе для финансового года, отличающегося от календарного.

`AccountingStandard::Ifrs` означает МСФО, `AccountingStandard::Ras` означает РСБУ. `ReportingPerimeter::Separate` относится к отдельному юридическому лицу. `Consolidated(ConsolidationScope)` задаёт подтверждённую группу в области эмитента. `ConsolidationScope::new(id)` принимает устойчивый идентификатор группы, `as_str()` возвращает его дословно. Если изменение состава консолидации нарушает сопоставимость, адаптер задаёт отдельный идентификатор периметра.

## Единицы, ошибки и сопоставимость

- `StatementFact::new(key, value, multiplier, publication, line)` проверяет тип периода для показателя (`PeriodDoesNotMatchMetric`) и положительный целый множитель формата `u64` (`ZeroMultiplier`). `value()` возвращает исходное `StatementValue<Decimal>`. `multiplier()` возвращает число единиц исходной валюты в единице таблицы. Например, для тысяч используется 1 000, для миллионов 1 000 000.
- Состояния значения означают `Published(number)` для опубликованного числа, включая ноль, `Unknown` для пропущенного числа и `NotApplicable` для неприменимого показателя. Прогнозы и сценарии лежат вне контракта факта отчётности.
- `amount_in_currency_units()` умножает число на исходный множитель и возвращает `Result<StatementValue<Money>, ValueError>`. Результат в исходной валюте и с шагом 10⁻¹⁸. Округление отсутствует. При переполнении возвращается `Overflow`, исходное число доступно через `value()`. Состояния `Unknown` и `NotApplicable` переходят в результат без денежной суммы.
- `key()` возвращает `FactKey`. Равенство и хеш ключа учитывают точный период с обеими датами либо точную дату состояния, а также эмитента, показатель с методикой, стандарт, периметр и валюту. Источник, масштаб и редакция принадлежат записи факта.
- `FactKey::check_comparable(other)` проверяет пригодность для одного ряда. При различии возвращает первую `Incompatibility`. Проверяет по порядку эмитента, показатель и методику, стандарт, периметр, валюту и вид периода. Два самостоятельных квартала или два годовых интервала могут входить в один ряд при разных датах. Сопоставление квартала с девятью месяцами, шести месяцев с девятью или финансового года с последними двенадцатью месяцами даёт `PeriodKind`. Перед числовым сравнением вызывай `amount_in_currency_units()` для каждого факта. Выбор общей датировки и базы для динамики выполняется в T016.
- `Methodology::new`, `ConsolidationScope::new` и `StatementLine::new` отклоняют пустые и пробельные строки. Для этого предусмотрены `EmptyMethodology`, `EmptyConsolidationScope`, `EmptyDocumentUrl` и `EmptyLineLocator`. Содержимое строк и идентификаторов проверяет адаптер. Сравнение строк учитывает регистр.

## Публикация и строка

`publication()` возвращает ссылку на `StatementPublication`. `revision` — `ProviderKey` с подтверждённым ключом версии в области источника. Один URL может раскрывать разные редакции, поэтому адаптер использует устойчивый идентификатор публикации и проверяет содержимое. `published_at` хранит `PublicationTime::Date` при точности до дня либо `PublicationTime::Moment` при известном моменте со смещением. Календарная дата сама по себе не определяет доступность внутри этого дня. `received_at` хранит отдельный момент получения. У повторной загрузки той же редакции `received_at` может измениться.

`line()` возвращает ссылку на `StatementLine`. Конструктор принимает вид формы, ссылку на документ, страницу от 1 при наличии, указатель строки и колонки и роль колонки. `form()`, `document_url()`, `page()`, `locator()` и `column_role()` выдают эти сведения для объяснения. Указатель может содержать обозначение полной, сокращённой или обобщённой формы, а для скрытого показателя — указатель области или примечания, подтверждающего пропуск. Употребление `ColumnRole::Comparative` указывает на сравнительную колонку. Признак пересмотра устанавливается по публикации отдельно. Ссылка сохраняется независимо от доступности документа. Модуль хранит сведения о факте без сортировки и обращений к сети.

T012 группирует редакции одного точного `FactKey`, использует `revision` и `published_at` и учитывает, что время повторной загрузки может отличаться. T016 строит каждый ряд для одной метрики, сверяет ключи периодов и приводит суммы к единицам валюты. Для двух рядов на общем графике нужна совместимость общих признаков и совпадение годовых интервалов. T017 использует исходное число, множитель, валюту, границы периода, `publication()` и `line()` для объяснения.
