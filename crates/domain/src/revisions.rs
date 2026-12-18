//! Выбор опубликованной редакции финансового факта на заданный момент.

use std::{collections::BTreeMap, error::Error, fmt};

use crate::{
    instruments::ProviderKey,
    provenance::{Moment, PublicationTime},
    statements::{FactKey, StatementFact},
};

/// Причина, по которой нельзя вернуть единственную редакцию факта на срезе.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RevisionError {
    /// Во входе нет ни одной записи с запрошенным точным ключом.
    NoMatchingFact,
    /// Все редакции запрошенного факта опубликованы позже среза.
    NotYetPublished,
    /// День публикации совпадает с днём среза, а доступность в этот момент неизвестна.
    PublicationTimeUncertain,
    /// Среди доступных редакций нельзя определить единственную последнюю.
    AmbiguousPublicationOrder,
    /// У одного идентификатора редакции обнаружены разные исходные данные.
    ConflictingRevision {
        /// Идентификатор редакции вместе с источником.
        revision: ProviderKey,
    },
}

impl fmt::Display for RevisionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoMatchingFact => formatter.write_str("факт с запрошенным ключом отсутствует"),
            Self::NotYetPublished => formatter.write_str("до среза факт ещё не опубликован"),
            Self::PublicationTimeUncertain => {
                formatter.write_str("в момент среза доступность редакции неизвестна")
            }
            Self::AmbiguousPublicationOrder => {
                formatter.write_str("невозможно определить последнюю редакцию")
            }
            Self::ConflictingRevision { revision } => write!(
                formatter,
                "конфликт редакции {} у источника {}",
                revision.as_str(),
                revision.source().as_str(),
            ),
        }
    }
}

impl Error for RevisionError {}

/// Выбирает последнюю редакцию точного ключа, опубликованную к включённому срезу.
///
/// Вход допускает произвольный порядок и записи других ключей. Точные отметки
/// сравниваются по UTC с наносекундной точностью. Публикация с точностью до дня
/// могла выйти в любой момент этого дня в календаре среза. Передай смещение
/// `cutoff`, соответствующее календарю дат источника, если такие даты есть во входе.
/// Для среза за весь день передай последний представимый момент этого дня.
///
/// Возвращает исходный факт, включая состояние значения, число в единицах
/// таблицы, множитель, идентификатор редакции и сведения о строке. При повторах
/// одной редакции сохраняется запись с наиболее ранним получением. Время
/// получения не ограничивает доступность и не упорядочивает разные редакции.
///
/// # Errors
///
/// Возвращает [`RevisionError::NoMatchingFact`] для отсутствующего ключа,
/// [`RevisionError::NotYetPublished`] для будущих публикаций,
/// [`RevisionError::PublicationTimeUncertain`] при неизвестной доступности
/// внутри дня и [`RevisionError::AmbiguousPublicationOrder`] при совпадении
/// или перекрытии времени последних редакций. Конфликт данных одной редакции
/// даёт [`RevisionError::ConflictingRevision`] независимо от даты среза.
pub fn select_revision<'a>(
    facts: impl IntoIterator<Item = &'a StatementFact>,
    key: &FactKey,
    cutoff: Moment,
) -> Result<&'a StatementFact, RevisionError> {
    let revisions = unique_revisions(facts.into_iter().filter(|fact| fact.key() == key))?;
    if revisions.is_empty() {
        return Err(RevisionError::NoMatchingFact);
    }

    let cutoff_time = cutoff.unix_timestamp();
    let mut latest: Option<(&StatementFact, PublicationBounds)> = None;
    let mut ambiguous = false;
    for fact in revisions.into_values() {
        let bounds = publication_bounds(fact.publication().published_at, cutoff.offset_minutes());
        if bounds.earliest > cutoff_time {
            continue;
        }
        if bounds.latest > cutoff_time {
            return Err(RevisionError::PublicationTimeUncertain);
        }

        // Только редакция с самым поздним концом интервала может быть последней.
        // Перекрытие с любой другой доступной редакцией делает её порядок неизвестным.
        match latest {
            None => latest = Some((fact, bounds)),
            Some((_, current)) if bounds.latest > current.latest => {
                ambiguous = bounds.earliest <= current.latest;
                latest = Some((fact, bounds));
            }
            Some((_, current)) => ambiguous |= current.earliest <= bounds.latest,
        }
    }

    match latest {
        None => Err(RevisionError::NotYetPublished),
        Some(_) if ambiguous => Err(RevisionError::AmbiguousPublicationOrder),
        Some((fact, _)) => Ok(fact),
    }
}

fn unique_revisions<'a>(
    facts: impl Iterator<Item = &'a StatementFact>,
) -> Result<BTreeMap<&'a ProviderKey, &'a StatementFact>, RevisionError> {
    let mut revisions = BTreeMap::new();
    let mut conflict = None;
    for fact in facts {
        let publication = fact.publication();
        let original = revisions.entry(&publication.revision).or_insert(fact);
        if original.value() != fact.value()
            || original.multiplier() != fact.multiplier()
            || original.publication().published_at != publication.published_at
            || original.line() != fact.line()
        {
            let revision = &publication.revision;
            conflict =
                Some(conflict.map_or(revision, |previous: &ProviderKey| previous.min(revision)));
        } else if reload_order(fact) < reload_order(original) {
            *original = fact;
        }
    }

    match conflict {
        Some(revision) => Err(RevisionError::ConflictingRevision {
            revision: revision.clone(),
        }),
        None => Ok(revisions),
    }
}

fn reload_order(fact: &StatementFact) -> (Moment, i16, Option<i16>) {
    let publication = fact.publication();
    let published_offset = match publication.published_at {
        PublicationTime::Date(_) => None,
        PublicationTime::Moment(moment) => Some(moment.offset_minutes()),
    };
    (
        publication.received_at,
        publication.received_at.offset_minutes(),
        published_offset,
    )
}

type UnixTime = (i64, u32);

#[derive(Clone, Copy)]
struct PublicationBounds {
    earliest: UnixTime,
    latest: UnixTime,
}

fn publication_bounds(publication: PublicationTime, offset_minutes: i16) -> PublicationBounds {
    match publication {
        PublicationTime::Moment(moment) => {
            let timestamp = moment.unix_timestamp();
            PublicationBounds {
                earliest: timestamp,
                latest: timestamp,
            }
        }
        PublicationTime::Date(date) => {
            // Полночь UTC существует для каждой Date. Сдвигаем только числовые
            // границы, чтобы крайние местные даты не требовали Moment вне его диапазона.
            let (midnight, _) = Moment::new(date, 0, 0, 0, 0, 0)
                .expect("любая Date представима в UTC")
                .unix_timestamp();
            let start = midnight - i64::from(offset_minutes) * 60;
            PublicationBounds {
                earliest: (start, 0),
                latest: (start + 86_399, 999_999_999),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        instruments::IssuerId,
        provenance::{Date, SourceId},
        statements::{
            AccountingStandard, ColumnRole, Metric, PeriodKind, ReportingInterval,
            ReportingPerimeter, StatementForm, StatementLine, StatementPeriod,
            StatementPublication, StatementValue,
        },
        values::Currency,
    };

    fn date(day: u8) -> Date {
        Date::new(2026, 3, day).unwrap()
    }

    fn moment(day: u8, hour: u8, nanosecond: u32, offset: i16) -> Moment {
        Moment::new(date(day), hour, 0, 0, nanosecond, offset).unwrap()
    }

    fn key(year: u16) -> FactKey {
        FactKey {
            issuer: IssuerId::new("demo-issuer").unwrap(),
            metric: Metric::Revenue,
            standard: AccountingStandard::Ifrs,
            perimeter: ReportingPerimeter::Separate,
            period: StatementPeriod::Over(
                ReportingInterval::new(
                    PeriodKind::Year,
                    Date::new(year, 1, 1).unwrap(),
                    Date::new(year, 12, 31).unwrap(),
                )
                .unwrap(),
            ),
            currency: Currency::Rub,
        }
    }

    fn fact(
        revision: &str,
        number: &str,
        published_at: PublicationTime,
        received_at: Moment,
    ) -> StatementFact {
        StatementFact::new(
            key(2025),
            StatementValue::Published(number.parse().unwrap()),
            1_000_000,
            StatementPublication {
                revision: ProviderKey::new(SourceId::new("demo-disclosure").unwrap(), revision)
                    .unwrap(),
                published_at,
                received_at,
            },
            StatementLine::new(
                StatementForm::IncomeStatement,
                format!("https://disclosure.example.invalid/{revision}.pdf"),
                None,
                "Выручка за 2025 год",
                ColumnRole::Current,
            )
            .unwrap(),
        )
        .unwrap()
    }

    fn example_facts() -> (StatementFact, StatementFact) {
        (
            fact(
                "original",
                "100",
                PublicationTime::Date(date(10)),
                moment(29, 12, 0, 180),
            ),
            fact(
                "revised",
                "105",
                PublicationTime::Moment(moment(20, 12, 1, 180)),
                moment(21, 12, 0, 180),
            ),
        )
    }

    #[test]
    fn selects_march_revisions_at_inclusive_cutoff() {
        let (original, revised) = example_facts();
        let facts = [&revised, &original];
        let key = original.key();

        assert_eq!(
            select_revision(facts, key, moment(9, 12, 0, 180)),
            Err(RevisionError::NotYetPublished)
        );
        assert_eq!(
            select_revision(facts, key, moment(15, 12, 0, 180)),
            Ok(&original)
        );
        assert_eq!(
            select_revision(facts, key, moment(20, 9, 0, 0)),
            Ok(&original)
        );
        let chosen = select_revision(facts, key, moment(20, 9, 1, 0)).unwrap();
        assert_eq!(chosen, &revised);
        assert_eq!(
            chosen.value(),
            StatementValue::Published("105".parse().unwrap())
        );
        assert_eq!(chosen.multiplier(), 1_000_000);
        assert_eq!(chosen.publication().revision.as_str(), "revised");
        assert_eq!(
            chosen.line().document_url(),
            "https://disclosure.example.invalid/revised.pdf"
        );
    }

    #[test]
    fn repeats_and_input_order_preserve_selection() {
        let (original, revised) = example_facts();
        let repeated = fact(
            "revised",
            "105",
            revised.publication().published_at,
            moment(25, 12, 0, 180),
        );
        for facts in [
            [&original, &revised, &revised, &repeated],
            [&repeated, &revised, &original, &revised],
            [&revised, &repeated, &revised, &original],
        ] {
            assert_eq!(
                select_revision(facts, original.key(), moment(20, 10, 0, 0)),
                Ok(&revised)
            );
        }
    }

    #[test]
    fn rejects_different_content_under_same_revision_even_before_publication() {
        let (original, revised) = example_facts();
        let conflicting = fact(
            "revised",
            "107",
            revised.publication().published_at,
            moment(25, 12, 0, 180),
        );
        let expected = RevisionError::ConflictingRevision {
            revision: revised.publication().revision.clone(),
        };
        for facts in [
            [&original, &revised, &conflicting],
            [&conflicting, &original, &revised],
        ] {
            assert_eq!(
                select_revision(facts, original.key(), moment(9, 11, 0, 180)),
                Err(expected.clone())
            );
        }
    }

    #[test]
    fn rejects_changes_in_scale_precision_or_source_line_of_same_revision() {
        let (original, _) = example_facts();
        let changed_line = StatementLine::new(
            StatementForm::IncomeStatement,
            original.line().document_url(),
            None,
            "Другая строка",
            ColumnRole::Current,
        )
        .unwrap();
        let expected = Err(RevisionError::ConflictingRevision {
            revision: original.publication().revision.clone(),
        });
        for (multiplier, published_at, line) in [
            (
                1_000,
                original.publication().published_at,
                original.line().clone(),
            ),
            (
                original.multiplier(),
                PublicationTime::Moment(moment(10, 11, 0, 180)),
                original.line().clone(),
            ),
            (
                original.multiplier(),
                original.publication().published_at,
                changed_line,
            ),
        ] {
            let changed = StatementFact::new(
                original.key().clone(),
                original.value(),
                multiplier,
                StatementPublication {
                    published_at,
                    ..original.publication().clone()
                },
                line,
            )
            .unwrap();
            assert_eq!(
                select_revision(
                    [&original, &changed],
                    original.key(),
                    moment(15, 12, 0, 180)
                ),
                expected
            );
        }
    }

    #[test]
    fn uses_exact_key_including_period_and_preserves_a_published_gap() {
        let (original, _) = example_facts();
        let other_year = StatementFact::new(
            key(2024),
            original.value(),
            original.multiplier(),
            original.publication().clone(),
            original.line().clone(),
        )
        .unwrap();
        let cutoff = moment(15, 12, 0, 180);
        assert!(original.key().check_comparable(other_year.key()).is_ok());
        assert_eq!(
            select_revision([&other_year], original.key(), cutoff),
            Err(RevisionError::NoMatchingFact)
        );
        assert_eq!(
            select_revision([], original.key(), cutoff),
            Err(RevisionError::NoMatchingFact)
        );
        assert_eq!(
            select_revision([&other_year, &original], original.key(), cutoff),
            Ok(&original)
        );

        let mut publication = original.publication().clone();
        publication.revision =
            ProviderKey::new(publication.revision.source().clone(), "missing-number").unwrap();
        publication.published_at = PublicationTime::Date(date(12));
        let unknown = StatementFact::new(
            original.key().clone(),
            StatementValue::Unknown,
            original.multiplier(),
            publication,
            original.line().clone(),
        )
        .unwrap();
        assert_eq!(
            select_revision([&unknown, &original], original.key(), cutoff),
            Ok(&unknown)
        );
    }

    #[test]
    fn day_precision_requires_the_whole_day_at_cutoff() {
        let (original, revised) = example_facts();
        let day_only = fact(
            "day-only",
            "110",
            PublicationTime::Date(date(20)),
            moment(19, 12, 0, 180),
        );
        let facts = [&day_only, &original];
        let key = original.key();
        let before_day = Moment::new(date(19), 23, 59, 59, 999_999_999, 180).unwrap();
        let day_end = Moment::new(date(20), 23, 59, 59, 999_999_999, 180).unwrap();
        assert_eq!(select_revision(facts, key, before_day), Ok(&original));
        assert_eq!(
            select_revision(facts, key, moment(20, 0, 0, 180)),
            Err(RevisionError::PublicationTimeUncertain)
        );
        assert_eq!(
            select_revision(facts, key, moment(20, 23, 0, 180)),
            Err(RevisionError::PublicationTimeUncertain)
        );
        assert_eq!(select_revision(facts, key, day_end), Ok(&day_only));
        assert_eq!(
            select_revision(facts, key, moment(21, 0, 0, 180)),
            Ok(&day_only)
        );
        assert_eq!(
            select_revision([&day_only, &revised], key, day_end),
            Err(RevisionError::AmbiguousPublicationOrder)
        );
    }

    #[test]
    fn orders_mixed_precision_in_cutoff_calendar_across_utc_midnight() {
        let day_only = fact(
            "day-only",
            "100",
            PublicationTime::Date(date(19)),
            moment(25, 12, 0, 180),
        );
        let exact = fact(
            "exact",
            "105",
            PublicationTime::Moment(moment(19, 22, 0, 0)),
            moment(26, 12, 0, 180),
        );
        let cutoff = moment(20, 2, 0, 180);
        assert_eq!(
            select_revision([&exact, &day_only], day_only.key(), cutoff),
            Ok(&exact)
        );
    }

    #[test]
    fn diagnoses_ties_without_using_revision_id_or_time_of_receipt() {
        let (original, revised) = example_facts();
        let same_day = fact(
            "same-day",
            "95",
            original.publication().published_at,
            moment(25, 9, 0, 180),
        );
        for facts in [[&same_day, &original], [&original, &same_day]] {
            assert_eq!(
                select_revision(facts, original.key(), moment(15, 23, 0, 180)),
                Err(RevisionError::AmbiguousPublicationOrder)
            );
        }
        for facts in [
            [&same_day, &original, &revised],
            [&revised, &original, &same_day],
        ] {
            assert_eq!(
                select_revision(facts, original.key(), moment(21, 1, 0, 180)),
                Ok(&revised)
            );
        }

        let mut publication = revised.publication().clone();
        publication.revision =
            ProviderKey::new(SourceId::new("other-source").unwrap(), "revised").unwrap();
        publication.published_at = PublicationTime::Moment(moment(20, 9, 1, 0));
        let tie = StatementFact::new(
            revised.key().clone(),
            StatementValue::Published("107".parse().unwrap()),
            revised.multiplier(),
            publication,
            revised.line().clone(),
        )
        .unwrap();
        assert_eq!(
            select_revision([&revised, &tie], revised.key(), moment(21, 1, 0, 180)),
            Err(RevisionError::AmbiguousPublicationOrder)
        );
    }

    #[test]
    fn handles_calendar_bounds_with_nonzero_cutoff_offsets() {
        for (year, month, day, offset) in [(1, 1, 1, 180), (9999, 12, 31, -180)] {
            let earliest_or_latest = Date::new(year, month, day).unwrap();
            let cutoff = Moment::new(earliest_or_latest, 12, 0, 0, 0, offset).unwrap();
            let original = fact(
                "day-only",
                "100",
                PublicationTime::Date(earliest_or_latest),
                cutoff,
            );
            assert_eq!(
                select_revision([&original], original.key(), cutoff),
                Err(RevisionError::PublicationTimeUncertain)
            );
        }
    }
}
