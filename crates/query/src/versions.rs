//! Columns of versions in one way of writing: 1.10 stays 1.10, and a whole version is 2 in every table, though one file has 2.0 and another one 2.

use std::any::Any;
use std::sync::Arc;

use datafusion::arrow::datatypes::SchemaRef;
use datafusion::catalog::{Session, TableProvider};
use datafusion::datasource::TableType;
use datafusion::error::Result;
use datafusion::logical_expr::Expr;
use datafusion::physical_plan::ExecutionPlan;

/// "2" of "2.0" and "2.00". None for any other text.
pub fn whole(text: &str) -> Option<&str> {
    let (a, b) = text.split_once('.')?;
    let digits = !a.is_empty() && a.bytes().all(|c| c.is_ascii_digit());
    (digits && !b.is_empty() && b.bytes().all(|c| c == b'0')).then_some(a)
}

/// The question that gives a table with these columns in that way. [`whole`] says the same of one text.
pub fn select(table: &str, schema: &SchemaRef, columns: &[String]) -> String {
    let quoted = |n: &str| format!("\"{}\"", n.replace('"', "\"\""));
    let all: Vec<String> = schema.fields().iter().map(|f| {
        let name = quoted(f.name());
        if columns.contains(f.name()) { format!("regexp_replace(arrow_cast({name}, 'Utf8'), '^([0-9]+)[.]0+$', '\\1') as {name}") } else { name }
    }).collect();
    format!("select {} from {}", all.join(", "), quoted(table))
}

/// A table of which some columns are read through another plan. A question sees a table with columns of text, and not the casts of that
/// plan: what it compares and puts in order is then judged as in any other table, and named by this one.
#[derive(Debug)]
pub struct Versions {
    plain: Arc<dyn TableProvider>,
    view: Arc<dyn TableProvider>,
    /// The places of the columns that are not the same in both.
    at: Vec<usize>,
}

impl Versions {
    pub fn new(plain: Arc<dyn TableProvider>, view: Arc<dyn TableProvider>, columns: &[String]) -> Versions {
        let at = plain.schema().fields().iter().enumerate().filter(|(_, f)| columns.contains(f.name())).map(|x| x.0).collect();
        Versions { plain, view, at }
    }
}

#[async_trait::async_trait]
impl TableProvider for Versions {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn schema(&self) -> SchemaRef {
        self.view.schema()
    }

    fn table_type(&self) -> TableType {
        TableType::Base
    }

    async fn scan(&self, state: &dyn Session, projection: Option<&Vec<usize>>, filters: &[Expr], limit: Option<usize>) -> Result<Arc<dyn ExecutionPlan>> {
        // A question that names none of them, such as a count of the rows, is one of the table itself.
        if projection.is_some_and(|p| !p.iter().any(|i| self.at.contains(i))) {
            return self.plain.scan(state, projection, filters, limit).await;
        }
        self.view.scan(state, projection, filters, limit).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_version_loses_its_zero() {
        for (text, want) in [("2.0", Some("2")), ("10.00", Some("10")), ("1.10", None), ("2", None), (".0", None), ("2.", None), ("A.0", None), ("1.0.0", None)] {
            assert_eq!(whole(text), want, "{text}");
        }
    }
}
