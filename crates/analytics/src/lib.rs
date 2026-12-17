//! Чистые расчёты над доменными данными Brokerist.
//!
//! Модули охватывают динамику и объяснение показателей отчётности, покупку
//! облигаций по бюджету, поступления до погашения и прибыль за срок.
//!
//! ## Импорт модулей
//!
//! ```
//! use brokerist_analytics::{explanation, flows, growth, purchase};
//! ```
//!
//! Компилятор отклоняет импорт отсутствующего модуля.
//!
//! ```compile_fail,E0432
//! use brokerist_analytics::missing_module;
//! ```

pub mod explanation;
pub mod flows;
pub mod growth;
pub mod purchase;
