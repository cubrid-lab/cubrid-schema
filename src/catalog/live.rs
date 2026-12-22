use super::{CatalogQuery, CatalogSource, CatalogValue, Rows, SourceError};
use cubrid_client::Client;
use cubrid_protocol::value::Value;

/// A catalog source backed by a live `cubrid-client` connection.
///
/// The source only issues the read-only statements in [`CatalogQuery`].
pub struct LiveSource {
    client: Client,
}

impl LiveSource {
    /// Connect with a `cubrid://user:password@host:port/database` DSN.
    pub fn connect(dsn: &str) -> Result<Self, cubrid_client::Error> {
        Ok(Self {
            client: Client::connect(dsn)?,
        })
    }

    /// Wrap an existing connection.
    pub fn from_client(client: Client) -> Self {
        Self { client }
    }

    /// Close the connection.
    pub fn close(mut self) -> Result<(), cubrid_client::Error> {
        self.client.close()
    }
}

impl CatalogSource for LiveSource {
    fn fetch(&mut self, query: &CatalogQuery) -> Result<Rows, SourceError> {
        let result = self
            .client
            .query(&query.sql(), &[])
            .map_err(|e| SourceError {
                query: query.clone(),
                message: e.to_string(),
            })?;
        Ok(Rows {
            columns: result.columns.iter().map(|c| c.name.clone()).collect(),
            rows: result
                .rows
                .into_iter()
                .map(|row| row.into_iter().map(convert).collect())
                .collect(),
        })
    }
}

fn convert(value: Value) -> CatalogValue {
    match value {
        Value::Null => CatalogValue::Null,
        Value::Short(v) => CatalogValue::Int(v.into()),
        Value::Int(v) => CatalogValue::Int(v.into()),
        Value::Long(v) => CatalogValue::Int(v),
        Value::String(s) => CatalogValue::Text(s),
        other => CatalogValue::Text(other.to_string()),
    }
}
