//! Доменные типы и инварианты рыночных данных Brokerist.
//!
//! Модули охватывают денежные величины, происхождение наблюдений, инструменты,
//! свечи и их ряды, отчётность, дивиденды и условия выплат по облигациям.
//!
//! ## Импорт модулей
//!
//! ```
//! use brokerist_domain::{
//!     bonds, candles, dividends, instruments, provenance, revisions, schedule, series,
//!     statements, values,
//! };
//! ```
//!
//! Компилятор отклоняет импорт отсутствующего модуля.
//!
//! ```compile_fail,E0432
//! use brokerist_domain::missing_module;
//! ```
#![forbid(unsafe_code)]

pub mod bonds;
pub mod candles;
pub mod dividends;
pub mod instruments;
pub mod provenance;
pub mod revisions;
pub mod schedule;
pub mod series;
pub mod statements;
pub mod values;
