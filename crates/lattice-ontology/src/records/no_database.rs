//! Stands in for `database.rs` in a build without the `sqlite` feature, where none can be opened.

use std::convert::Infallible;
use std::path::Path;

use super::{QueryOptions, QueryRecord, RecordError, TotalsOptions, TotalsRow};
use crate::schema::Schema;

pub(crate) struct Database(Infallible);

impl Database {
    pub(crate) fn open(path: &Path) -> Result<Self, RecordError> {
        let reason = if super::is_server(path) {
            super::import::NO_POSTGRES
        } else {
            super::import::NO_SQLITE
        };
        Err(RecordError::at(0, reason))
    }

    pub(crate) fn take_sql(&self) -> Vec<String> {
        match self.0 {}
    }

    pub(crate) fn take_notes(&self) -> Vec<String> {
        match self.0 {}
    }

    pub(crate) fn query_records(
        &self,
        _: &Schema,
        _: &str,
        _: &QueryOptions,
    ) -> Result<Vec<QueryRecord>, RecordError> {
        match self.0 {}
    }

    pub(crate) fn query_totals(
        &self,
        _: &Schema,
        _: &str,
        _: &QueryOptions,
        _: &TotalsOptions,
    ) -> Result<Vec<TotalsRow>, RecordError> {
        match self.0 {}
    }
}
