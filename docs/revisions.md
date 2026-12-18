# Редакция финансового факта на заданный момент

[`brokerist_domain::revisions::select_revision`](../crates/domain/src/revisions.rs) принимает ссылки на факты в произвольном порядке, точный [`FactKey`](statements.md) и включённый [`Moment`](provenance.md) среза. Полное равенство ключа включает эмитента, показатель с его методикой, стандарт, периметр, точный период и валюту. Записи с другими ключами пропускаются.

## Правила выбора

- У точной публикации момент раскрытия сравнивается по UTC с точностью до наносекунд. Редакция доступна с самого момента публикации.
- Для публикаций, датированных только днём, вызывающий код задаёт календарь этих дат через смещение среза. Время раскрытия может приходиться на любую часть указанного дня. До этого дня редакция ещё недоступна, после его окончания доступна. Для среза внутри такого дня возвращается неопределённость. Для среза за весь день передай последнее представимое время суток через `Moment::new(date, 23, 59, 59, 999_999_999, offset_minutes)` и обработай возможную ошибку диапазона. Исходная дата публикации сохраняет точность до дня.
- Достоверно последняя из доступных редакций должна быть позже каждой другой доступной редакции. У разных редакций с одинаковым точным моментом, с одинаковым днём или с точным временем внутри дня другой редакции порядок не определён. Более поздняя достоверная публикация разрешает такую неопределённость для последующего среза.
- Полный `ProviderKey` включает источник и идентификатор редакции. Повтор с совпадающими исходным значением, множителем, временем и точностью публикации и указателем строки учитывается один раз. Точные отметки с разным смещением могут обозначать один момент. Из повторов возвращается исходная запись с самым ранним `received_at`. При равном моменте получения порядок представлений определяется смещениями получения и публикации. Эти правила не меняют выбранную редакцию или исходную сумму. Для разных редакций момент загрузки и порядок идентификаторов не определяют доступность и свежесть.
- Конфликт содержимого одного идентификатора регистрируется для всех записей точного ключа, даже если срез предшествует публикации. Если конфликтов несколько, возвращается первый в порядке `ProviderKey`. Если источники используют несопоставимые календари или требуется приоритет поставщика, вызывающий код предварительно подбирает вход. Функция сравнивает переданные публикации по времени раскрытия.

## Результат и диагностика

Результат `Ok(&StatementFact)` сохраняет исходную строку, редакцию, точность публикации и состояние `Published(Decimal)`, `Unknown` или `NotApplicable`. Число остаётся в единицах таблицы с точностью [`Decimal`](values.md), знак, валюта и целый множитель сохраняются. Для сравнения сумм T016 явно вызывает `amount_in_currency_units()` и отдельно обрабатывает переполнение и отсутствие числа. Для T017 доступны `value()`, `multiplier()`, `line()` и `publication()`.

| `RevisionError` | Когда возвращается |
| --- | --- |
| `NoMatchingFact` | Нет записей с запрошенным точным ключом. |
| `NotYetPublished` | Все публикации этого ключа относятся к будущему. |
| `PublicationTimeUncertain` | Может уже существовать более свежая редакция, но раскрытие известно только с точностью до дня среза. Ранее опубликованная редакция не устраняет эту неопределённость. |
| `AmbiguousPublicationOrder` | Две или более доступные редакции претендуют на последнее место. |
| `ConflictingRevision { revision }` | Записи одной редакции расходятся в исходных данных, точности или времени публикации либо указателе строки. |

## Пример

Два вымышленных раскрытия годовой выручки содержат 100 млн ₽ и 105 млн ₽. Первое датировано 10 марта, второе вышло 20 марта в 12:00 при смещении +03:00. Обе записи получены после соответствующих срезов.

```rust
use brokerist_domain::instruments::{IssuerId, ProviderKey};
use brokerist_domain::provenance::{Date, Moment, PublicationTime, SourceId};
use brokerist_domain::revisions::{select_revision, RevisionError};
use brokerist_domain::statements::{
    AccountingStandard, ColumnRole, FactKey, Metric, PeriodKind, ReportingInterval,
    ReportingPerimeter, StatementFact, StatementForm, StatementLine, StatementPeriod,
    StatementPublication, StatementValue,
};
use brokerist_domain::values::Currency;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = SourceId::new("demo-disclosure")?;
    let key = FactKey {
        issuer: IssuerId::new("demo-issuer")?,
        metric: Metric::Revenue,
        standard: AccountingStandard::Ifrs,
        perimeter: ReportingPerimeter::Separate,
        period: StatementPeriod::Over(ReportingInterval::new(
            PeriodKind::Year, "2025-01-01".parse()?, "2025-12-31".parse()?,
        )?),
        currency: Currency::Rub,
    };
    let march = |day| Date::new(2026, 3, day);
    let at = |day, hour| Moment::new(march(day)?, hour, 0, 0, 0, 180);
    let make_fact = |id: &str, number: &str, published_at, received_at|
        -> Result<StatementFact, Box<dyn std::error::Error>> {
        Ok(StatementFact::new(
            key.clone(),
            StatementValue::Published(number.parse()?),
            1_000_000,
            StatementPublication {
                revision: ProviderKey::new(source.clone(), id)?,
                published_at,
                received_at,
            },
            StatementLine::new(
                StatementForm::IncomeStatement,
                format!("https://disclosure.example.invalid/{id}.pdf"),
                None,
                "Выручка за 2025 год",
                ColumnRole::Current,
            )?,
        )?)
    };

    let first = make_fact("v1", "100", PublicationTime::Date(march(10)?), at(25, 16)?)?;
    let corrected = make_fact("v2", "105", PublicationTime::Moment(at(20, 12)?), at(25, 17)?)?;
    let repeated = make_fact("v2", "105", corrected.publication().published_at, at(27, 16)?)?;
    let facts = [&repeated, &first, &corrected];

    let unavailable = select_revision(facts, &key, at(9, 12)?);
    assert_eq!(unavailable, Err(RevisionError::NotYetPublished));
    println!("09.03, {}", unavailable.unwrap_err());

    for (day, hour, expected, revision) in [
        (15, 12, "100", "v1"),
        (20, 11, "100", "v1"),
        (20, 12, "105", "v2"),
    ] {
        let fact = select_revision(facts, &key, at(day, hour)?)?;
        assert_eq!(fact.value(), StatementValue::Published(expected.parse()?));
        assert_eq!(fact.multiplier(), 1_000_000);
        assert_eq!(fact.publication().revision.as_str(), revision);
        let StatementValue::Published(value) = fact.value() else { unreachable!() };
        println!("{}.03 {:02}:00, {} млн ₽, {}", day, hour, value, revision);
    }
    Ok(())
}
```
