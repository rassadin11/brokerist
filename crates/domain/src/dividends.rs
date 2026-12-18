//! История сообщений о дивидендах на одну акцию конкретного класса.

use std::{collections::btree_map::Entry, collections::BTreeMap, error::Error, fmt};

use crate::{
    instruments::{AssetKind, Catalog, InstrumentId},
    provenance::{Date, Provenance, SourceId},
    values::{Decimal, Money},
};

/// Содержание сообщения о дивиденде.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DividendStage {
    /// Совет директоров рекомендовал сумму.
    Recommended,
    /// Собрание акционеров утвердило дивиденд.
    Approved,
    /// Исполнение подтверждено первичным сообщением по этому классу акций.
    Paid {
        /// Известный охват исполнения, например «номинальные держатели».
        coverage: Option<String>,
    },
    /// Поставщик указал выплату, которую ещё нужно сверить с первичным раскрытием.
    ReportedByProvider,
    /// Сообщение об отменённом дивиденде.
    Cancelled,
}

/// Одна редакция исходного сообщения по конкретному классу акций.
/// Перед использованием в истории поля проверяет [`DividendHistory::insert`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DividendEvent {
    /// Идентификатор класса акции из каталога.
    pub instrument: InstrumentId,
    /// Устойчивый ключ сообщения в области источника и класса акции.
    pub message_id: String,
    /// Порядковый номер редакции этого сообщения. Больший номер новее.
    pub revision: u32,
    /// Указатель на соответствующее решение, если оно известно источнику.
    pub decision_id: Option<String>,
    /// Стадия, которую подтверждает исходное сообщение.
    pub stage: DividendStage,
    /// Точная неотрицательная сумма в единицах валюты на одну акцию.
    pub amount_per_share: Money,
    /// Календарная дата реестра, если известна.
    pub record_date: Option<Date>,
    /// Календарная дата исполнения по сообщению, если известна.
    pub payment_date: Option<Date>,
    /// Календарный крайний срок перечисления, если известен.
    pub payment_deadline: Option<Date>,
    /// Источник и исходные метаданные публикации и получения.
    pub provenance: Provenance,
}

/// Причина отказа в регистрации сообщения.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DividendError {
    /// Инструмент отсутствует в справочном каталоге.
    UnknownInstrument,
    /// Каталожный инструмент не является классом акции.
    NotShare,
    /// Сумма на одну акцию меньше нуля.
    NegativeAmount,
    /// Ключ сообщения пуст или содержит только пробельные символы.
    EmptyMessageId,
    /// Та же редакция сообщения уже сохранена с другим содержанием.
    ConflictingRevision,
}

impl fmt::Display for DividendError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::UnknownInstrument => "инструмент отсутствует в каталоге",
            Self::NotShare => "дивиденды относятся к классу акций",
            Self::NegativeAmount => "отрицательная сумма дивиденда",
            Self::EmptyMessageId => "пустой ключ сообщения о дивиденде",
            Self::ConflictingRevision => "конфликт содержимого редакции сообщения о дивиденде",
        })
    }
}

impl Error for DividendError {}

type Revisions = BTreeMap<u32, DividendEvent>;
type Messages = BTreeMap<String, Revisions>;

/// История в памяти. Сообщения каждого класса акции и источника хранятся отдельно.
#[derive(Debug, Default)]
pub struct DividendHistory {
    by_share: BTreeMap<InstrumentId, BTreeMap<SourceId, Messages>>,
}

impl DividendHistory {
    /// Регистрирует редакцию сообщения. Повтор сохраняет первую запись,
    /// в том числе при другом `received_at`.
    ///
    /// # Errors
    ///
    /// Возвращает [`DividendError`] для отсутствующего инструмента, актива
    /// другого типа, отрицательной суммы, пустого ключа или конфликта
    /// содержимого одной редакции. При ошибке история сохраняется.
    pub fn insert(
        &mut self,
        catalog: &Catalog,
        mut event: DividendEvent,
    ) -> Result<(), DividendError> {
        let instrument = catalog
            .instrument(&event.instrument)
            .ok_or(DividendError::UnknownInstrument)?;
        if instrument.kind != AssetKind::Share {
            return Err(DividendError::NotShare);
        }
        if event.amount_per_share.amount < Decimal::ZERO {
            return Err(DividendError::NegativeAmount);
        }
        if event.message_id.trim().is_empty() {
            return Err(DividendError::EmptyMessageId);
        }

        let revisions = self
            .by_share
            .entry(event.instrument.clone())
            .or_default()
            .entry(event.provenance.source.clone())
            .or_default()
            .entry(event.message_id.clone())
            .or_default();
        match revisions.entry(event.revision) {
            Entry::Vacant(slot) => {
                slot.insert(event);
                Ok(())
            }
            Entry::Occupied(slot) => {
                let stored = slot.get();
                event.provenance.received_at = stored.provenance.received_at;
                if event == *stored {
                    Ok(())
                } else {
                    Err(DividendError::ConflictingRevision)
                }
            }
        }
    }

    /// Возвращает новейшие редакции всех сообщений о классе акции от источника
    /// по возрастанию ключей сообщений. При отсутствии записей выдача пуста.
    pub fn events_for(
        &self,
        instrument: &InstrumentId,
        source: &SourceId,
    ) -> impl Iterator<Item = &DividendEvent> {
        self.messages_for(instrument, source)
            .into_iter()
            .flat_map(BTreeMap::values)
            .filter_map(|revisions| revisions.last_key_value().map(|(_, event)| event))
    }

    /// Возвращает подтверждённые исполнения из [`Self::events_for`]
    /// в том же порядке с исходной суммой на акцию и известным охватом.
    pub fn payments_for(
        &self,
        instrument: &InstrumentId,
        source: &SourceId,
    ) -> impl Iterator<Item = &DividendEvent> {
        self.events_for(instrument, source)
            .filter(|event| matches!(event.stage, DividendStage::Paid { .. }))
    }

    /// Возвращает все редакции одного сообщения по возрастанию их номеров.
    /// При неизвестном ключе, источнике или классе акции выдача пуста.
    pub fn revisions_for(
        &self,
        instrument: &InstrumentId,
        source: &SourceId,
        message_id: &str,
    ) -> impl Iterator<Item = &DividendEvent> {
        self.messages_for(instrument, source)
            .and_then(|messages| messages.get(message_id))
            .into_iter()
            .flat_map(BTreeMap::values)
    }

    fn messages_for(&self, instrument: &InstrumentId, source: &SourceId) -> Option<&Messages> {
        self.by_share.get(instrument)?.get(source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        instruments::{CryptoAsset, Instrument, Issuer, IssuerId, IssuerLink, ProviderKey},
        provenance::{Moment, PublicationTime},
        values::Currency,
    };

    fn source() -> SourceId {
        SourceId::new("demo-issuer").unwrap()
    }

    fn catalog() -> Catalog {
        let mut catalog = Catalog::default();
        let issuer = IssuerId::new("demo-company").unwrap();
        catalog
            .insert_issuer(Issuer {
                id: issuer.clone(),
                name: "Орион".to_owned(),
            })
            .unwrap();
        for (id, kind) in [
            ("A1", AssetKind::Share),
            ("A2", AssetKind::Share),
            ("B1", AssetKind::Bond),
        ] {
            catalog
                .insert_instrument(Instrument {
                    id: InstrumentId::new(id).unwrap(),
                    kind,
                    issuer: IssuerLink::Confirmed {
                        issuer: issuer.clone(),
                        evidence: ProviderKey::new(source(), id).unwrap(),
                    },
                })
                .unwrap();
        }
        catalog
            .insert_instrument(Instrument {
                id: InstrumentId::new("BTCUSDT").unwrap(),
                kind: AssetKind::CryptoPair(CryptoAsset::Btc),
                issuer: IssuerLink::Unknown,
            })
            .unwrap();
        catalog
    }

    fn event(id: &str, message: &str, stage: DividendStage, amount: &str) -> DividendEvent {
        DividendEvent {
            instrument: InstrumentId::new(id).unwrap(),
            message_id: message.to_owned(),
            revision: 1,
            decision_id: Some("demo-decision".to_owned()),
            stage,
            amount_per_share: Money {
                amount: amount.parse().unwrap(),
                currency: Currency::Rub,
            },
            record_date: None,
            payment_date: None,
            payment_deadline: None,
            provenance: Provenance {
                source: source(),
                source_reference: Some(format!("https://example.invalid/{message}")),
                trading_date: None,
                event_at: None,
                received_at: Moment::from_unix_timestamp(1_751_155_200, 0).unwrap(),
                published_at: None,
            },
        }
    }

    #[test]
    fn selects_paid_amounts_by_class_without_replaying_messages() {
        let catalog = catalog();
        let mut history = DividendHistory::default();
        let mut common = event(
            "A1",
            "payment",
            DividendStage::Paid {
                coverage: Some("номинальные держатели".to_owned()),
            },
            "3",
        );
        common.record_date = Some("2025-06-10".parse().unwrap());
        common.payment_date = Some("2025-06-18".parse().unwrap());
        common.payment_deadline = Some("2025-06-30".parse().unwrap());
        common.provenance.published_at = Some(PublicationTime::Date("2025-06-19".parse().unwrap()));
        let mut retry = common.clone();
        retry.provenance.received_at = Moment::from_unix_timestamp(1_751_155_201, 0).unwrap();
        let preferred = event("A2", "payment", DividendStage::Paid { coverage: None }, "5");
        for message in [
            common.clone(),
            retry,
            preferred.clone(),
            event("A1", "recommendation", DividendStage::Recommended, "2.8"),
            event("A1", "approval", DividendStage::Approved, "3"),
        ] {
            history.insert(&catalog, message).unwrap();
        }

        assert_eq!(
            history
                .payments_for(&common.instrument, &source())
                .collect::<Vec<_>>(),
            vec![&common]
        );
        assert_eq!(
            history
                .payments_for(&preferred.instrument, &source())
                .collect::<Vec<_>>(),
            vec![&preferred]
        );
        let messages: Vec<_> = history
            .events_for(&common.instrument, &source())
            .map(|event| event.message_id.as_str())
            .collect();
        assert_eq!(messages, ["approval", "payment", "recommendation"]);
    }

    #[test]
    fn retains_unconfirmed_provider_payment_and_cancellation_without_paying() {
        let catalog = catalog();
        let mut history = DividendHistory::default();
        let mut broker = event("A1", "payment", DividendStage::ReportedByProvider, "3");
        broker.provenance.source = SourceId::new("demo-broker").unwrap();
        broker.payment_date = Some("2025-06-18".parse().unwrap());
        let mut cancelled = event("A1", "cancelled", DividendStage::Cancelled, "1");
        cancelled.provenance.source = broker.provenance.source.clone();
        for message in [broker.clone(), cancelled.clone()] {
            history.insert(&catalog, message).unwrap();
        }

        let instrument = &broker.instrument;
        let broker_source = &broker.provenance.source;
        assert_eq!(
            history
                .events_for(instrument, broker_source)
                .collect::<Vec<_>>(),
            vec![&cancelled, &broker]
        );
        assert_eq!(history.payments_for(instrument, broker_source).count(), 0);
        assert_eq!(history.events_for(instrument, &source()).count(), 0);
    }

    #[test]
    fn uses_latest_revision_and_keeps_conflicts_out_of_history() {
        let catalog = catalog();
        let mut history = DividendHistory::default();
        let old = event("A1", "payment", DividendStage::Paid { coverage: None }, "3");
        let mut corrected = old.clone();
        corrected.revision = 2;
        corrected.amount_per_share.amount = "3.000000000000000001".parse().unwrap();
        let mut conflicting = corrected.clone();
        conflicting.amount_per_share.currency = Currency::Usd;
        history.insert(&catalog, corrected.clone()).unwrap();
        history.insert(&catalog, old.clone()).unwrap();
        assert_eq!(
            history.insert(&catalog, conflicting),
            Err(DividendError::ConflictingRevision)
        );

        let instrument = &old.instrument;
        assert_eq!(
            history
                .payments_for(instrument, &source())
                .collect::<Vec<_>>(),
            vec![&corrected]
        );
        assert_eq!(
            history
                .revisions_for(instrument, &source(), "payment")
                .collect::<Vec<_>>(),
            vec![&old, &corrected]
        );

        let mut other_message = corrected.clone();
        other_message.message_id = "payment-2".to_owned();
        history.insert(&catalog, other_message.clone()).unwrap();
        assert_eq!(
            history
                .payments_for(instrument, &source())
                .collect::<Vec<_>>(),
            vec![&corrected, &other_message]
        );

        let mut cancellation = corrected.clone();
        cancellation.revision = 3;
        cancellation.stage = DividendStage::Cancelled;
        history.insert(&catalog, cancellation).unwrap();
        assert_eq!(
            history
                .payments_for(instrument, &source())
                .collect::<Vec<_>>(),
            vec![&other_message]
        );
    }

    #[test]
    fn rejects_invalid_rows_and_preserves_explicit_zero() {
        let catalog = catalog();
        let mut history = DividendHistory::default();
        let stage = DividendStage::Paid { coverage: None };
        for (id, message, amount, error) in [
            ("B1", "first", "1", DividendError::NotShare),
            ("BTCUSDT", "first", "1", DividendError::NotShare),
            ("missing", "first", "1", DividendError::UnknownInstrument),
            ("A1", "first", "-0.01", DividendError::NegativeAmount),
            ("A1", " \t", "1", DividendError::EmptyMessageId),
        ] {
            assert_eq!(
                history.insert(&catalog, event(id, message, stage.clone(), amount)),
                Err(error)
            );
            assert_eq!(
                history
                    .events_for(&InstrumentId::new(id).unwrap(), &source())
                    .count(),
                0
            );
        }

        let zero = event("A1", "first", stage, "0");
        history.insert(&catalog, zero.clone()).unwrap();
        assert_eq!(
            history.payments_for(&zero.instrument, &source()).next(),
            Some(&zero)
        );
    }
}
