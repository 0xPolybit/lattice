//! What a query on PostgreSQL needs that one on SQLite does not: a connection, and SQL that keeps to the
//! types of the columns. PostgreSQL refuses to compare a number with text, orders text by the rules of a
//! language, and shows times in the time zone of the session.

#![cfg_attr(not(feature = "postgres"), allow(dead_code))]

use serde_json::Value;
use time::format_description::well_known::Rfc3339;
use time::UtcOffset;

use super::database::text;
use super::parse_timestamp;
use crate::query::AttributeInfo;

/// What a column holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Type {
    Integer,
    Numeric,
    Float,
    Text,
    Boolean,
    Date,
    /// A date and time without a time zone, which is read as UTC.
    Time,
    ZonedTime,
    Uuid,
    Array,
    Binary,
    /// Compared as the text that PostgreSQL shows for it, such as a value of an enum.
    Other,
}

impl Type {
    /// From the name in `pg_type`.
    pub(super) fn of(name: &str) -> Self {
        match name {
            "int2" | "int4" | "int8" => Type::Integer,
            "numeric" => Type::Numeric,
            "float4" | "float8" => Type::Float,
            "text" | "varchar" => Type::Text,
            "bool" => Type::Boolean,
            "date" => Type::Date,
            "timestamp" => Type::Time,
            "timestamptz" => Type::ZonedTime,
            "uuid" => Type::Uuid,
            "bytea" => Type::Binary,
            _ if name.starts_with('_') => Type::Array,
            _ => Type::Other,
        }
    }

    /// Whether PostgreSQL compares two columns as they are.
    pub(super) fn fits(self, other: Type) -> bool {
        let is_number = |ty| matches!(ty, Type::Integer | Type::Numeric);
        (self == other && self != Type::Other) || (is_number(self) && is_number(other))
    }
}

/// A column as text.
pub(super) fn as_text(column: &str, ty: Type) -> String {
    match ty {
        Type::Text => column.to_string(),
        _ => format!("CAST({column} AS TEXT)"),
    }
}

/// The value of an attribute, or `None` when a column of this type cannot hold it. A date and a time are
/// given as text, the way SQLite gives them.
pub(super) fn value(column: &str, ty: Type, attribute: &AttributeInfo) -> Option<String> {
    let given = format!("NULLIF({column}, '')");
    if attribute.many {
        return match ty {
            Type::Array => Some(format!("CAST(to_json({column}) AS TEXT)")),
            Type::Text | Type::Other => Some(format!("NULLIF({}, '')", as_text(column, ty))),
            _ => None,
        };
    }
    Some(match (attribute.ty.as_str(), ty) {
        (_, Type::Array | Type::Binary) => return None,
        ("integer" | "decimal", Type::Numeric) => column.to_string(),
        ("integer" | "decimal", Type::Integer) => format!("CAST({column} AS NUMERIC)"),
        // Through its text, 0.1 is 0.1 and not the nearest binary fraction.
        ("integer" | "decimal", Type::Float) => format!("CAST(CAST({column} AS TEXT) AS NUMERIC)"),
        ("integer" | "decimal", Type::Text) => format!("CAST({given} AS NUMERIC)"),
        ("boolean", Type::Boolean) => format!("CAST({column} AS TEXT)"),
        ("boolean", Type::Integer) => {
            format!("CASE {column} WHEN 1 THEN 'true' WHEN 0 THEN 'false' END")
        }
        ("boolean", Type::Text) => format!("{given} COLLATE \"C\""),
        ("date", Type::Date) => format!("to_char({column}, 'YYYY-MM-DD')"),
        ("date", Type::Text) => format!("to_char(CAST({given} AS DATE), 'YYYY-MM-DD')"),
        ("datetime", Type::ZonedTime) => moment(&format!("{column} AT TIME ZONE 'UTC'")),
        ("datetime", Type::Time) => moment(column),
        ("datetime", Type::Date) => moment(&format!("CAST({column} AS TIMESTAMP)")),
        ("datetime", Type::Text) => {
            moment(&format!("CAST({given} AS TIMESTAMPTZ) AT TIME ZONE 'UTC'"))
        }
        ("integer" | "decimal" | "boolean" | "date" | "datetime", _) => return None,
        // Text is ordered by its characters, and not by the rules of a language.
        _ if attribute.name == "id" => format!("{} COLLATE \"C\"", as_text(column, ty)),
        _ => format!("NULLIF({}, '') COLLATE \"C\"", as_text(column, ty)),
    })
}

fn moment(time: &str) -> String {
    format!("to_char({time}, 'YYYY-MM-DD HH24:MI:SS.US')")
}

/// Whether a column has a value that would be read as something else, or `None` when its type has none.
pub(super) fn is_wrong(column: &str, ty: Type, attribute: &str) -> Option<String> {
    let pattern = match (attribute, ty) {
        ("integer" | "decimal", Type::Numeric | Type::Float) => {
            return Some(format!(
                "CAST({column} AS TEXT) IN ('NaN', 'Infinity', '-Infinity')"
            ))
        }
        ("date" | "datetime", Type::Date | Type::Time | Type::ZonedTime) => {
            return Some(format!("NOT isfinite({column})"))
        }
        ("boolean", Type::Integer) => return Some(format!("{column} NOT IN (0, 1)")),
        ("integer" | "decimal", Type::Text) => {
            r"[+-]?([0-9]+[.]?[0-9]*|[.][0-9]+)([eE][+-]?[0-9]+)?"
        }
        ("boolean", Type::Text) => "true|false",
        ("date", Type::Text) => "[0-9]{4}-[0-9]{2}-[0-9]{2}",
        ("datetime", Type::Text) => {
            r"[0-9]{4}-[0-9]{2}-[0-9]{2}([ T][0-9]{2}:[0-9]{2}(:[0-9]{2}([.][0-9]+)?)?([Zz]|[+-][0-9]{2}(:?[0-9]{2})?)?)?"
        }
        _ => return None,
    };
    Some(format!("{column} <> '' AND {column} !~ '^({pattern})$'"))
}

/// A comparison with the plain column, which lets the database use an index, or `None` when that would
/// not give the same answer as comparing the value of the attribute.
pub(super) fn plain_comparison(
    column: &str,
    ty: Type,
    attribute: &str,
    operator: &str,
    expected: &Value,
) -> Option<String> {
    let literal = match (attribute, ty, expected) {
        ("integer" | "decimal", Type::Integer | Type::Numeric, value) => value.to_string(),
        ("boolean", Type::Boolean, value) => value.to_string().to_uppercase(),
        ("date", Type::Date, Value::String(day)) => format!("DATE {}", text(day)),
        ("datetime", Type::ZonedTime, Value::String(time)) => {
            format!("TIMESTAMPTZ {}", text(&utc(time)?.format(&Rfc3339).ok()?))
        }
        ("datetime", Type::Time, Value::String(time)) => {
            format!("TIMESTAMP {}", text(&moment_literal(time)?))
        }
        ("integer" | "decimal" | "boolean" | "date" | "datetime", _, _) => return None,
        (_, Type::Text, Value::String(value)) if operator == "=" => text(value),
        (_, Type::Uuid, Value::String(value)) if operator == "=" && is_uuid(value) => text(value),
        // An id such as 12 in a column of numbers.
        (_, Type::Integer, Value::String(value)) if operator == "=" => {
            let number = value.parse::<i64>().ok()?;
            (number.to_string() == *value).then(|| value.clone())?
        }
        _ => return None,
    };
    Some(format!("{column} {operator} {literal}"))
}

fn utc(time: &str) -> Option<time::OffsetDateTime> {
    Some(parse_timestamp(time).ok()?.to_offset(UtcOffset::UTC))
}

/// A time as `moment` writes it.
pub(super) fn moment_literal(time: &str) -> Option<String> {
    let time = utc(time)?;
    let (hour, minute, second, micro) = time.to_hms_micro();
    Some(format!(
        "{} {hour:02}:{minute:02}:{second:02}.{micro:06}",
        time.date()
    ))
}

/// Whether the text is what PostgreSQL shows for a uuid.
fn is_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => matches!(byte, b'0'..=b'9' | b'a'..=b'f'),
        })
}

#[cfg(feature = "postgres")]
pub(super) use server::Server;

#[cfg(feature = "postgres")]
mod server {
    use std::cell::RefCell;
    use std::error::Error;
    use std::net::IpAddr;
    use std::sync::Arc;
    use std::time::Duration;

    use postgres::config::{Host, SslMode};
    use postgres::{Client, Config, SimpleQueryMessage};
    use tokio_postgres_rustls::MakeRustlsConnect;

    use crate::records::RecordError;

    /// Nothing can be written in this, and every statement of an answer reads the same state.
    const BEGIN: &str = "BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY;
SET LOCAL TimeZone = 'UTC'; SET LOCAL DateStyle = 'ISO'; SET LOCAL standard_conforming_strings = on";

    pub(crate) struct Server(RefCell<Client>);

    impl Server {
        /// Connects to the address in an environment variable. It can hold a password, so no message
        /// repeats any of it.
        pub(crate) fn open(variable: &str) -> Result<Self, RecordError> {
            let address = std::env::var(variable).map_err(|_| {
                RecordError::at(
                    0,
                    format!("the environment variable '{variable}' is not set; put the address of the database in it, such as postgres://reader:password@host/shop"),
                )
            })?;
            // Certificates are always checked in full, which is what these two ask for.
            let address = address
                .replace("sslmode=verify-full", "sslmode=require")
                .replace("sslmode=verify-ca", "sslmode=require");
            let mut config: Config = address.trim().parse().map_err(|_| {
                RecordError::at(
                    0,
                    format!("'{variable}' does not hold a PostgreSQL address that can be read, such as postgres://reader:password@host/shop; write a special character in the password as its percent code, such as %40 for @, and leave out options that Lattice does not know"),
                )
            })?;
            if config.get_ssl_mode() == SslMode::Prefer {
                config.ssl_mode(if is_local(&config) {
                    SslMode::Disable
                } else {
                    SslMode::Require
                });
            }
            if config.get_connect_timeout().is_none() {
                config.connect_timeout(Duration::from_secs(10));
            }
            if config.get_application_name().is_none() {
                config.application_name("lattice");
            }
            let tls = connector().map_err(|error| cannot_open(variable, &error))?;
            let client = config
                .connect(tls)
                .map_err(|error| cannot_open(variable, &describe(&error)))?;
            let server = Self(RefCell::new(client));
            server
                .rows(BEGIN)
                .map_err(|error| cannot_open(variable, &error))?;
            Ok(server)
        }

        /// The rows of a statement, with every value as text.
        pub(crate) fn rows(&self, sql: &str) -> Result<Vec<Vec<Option<String>>>, String> {
            let mut client = self.0.borrow_mut();
            let messages = client.simple_query(sql).map_err(|error| {
                // An error ends the transaction, and the next question needs one.
                let _ = client.batch_execute(&format!("ROLLBACK; {BEGIN}"));
                describe(&error)
            })?;
            let rows = messages.iter().filter_map(|message| match message {
                SimpleQueryMessage::Row(row) => Some(row),
                _ => None,
            });
            Ok(rows
                .map(|row| {
                    let cells = 0..row.len();
                    cells.map(|at| row.get(at).map(str::to_string)).collect()
                })
                .collect())
        }
    }

    fn cannot_open(variable: &str, error: &str) -> RecordError {
        RecordError::io(
            0,
            format!("cannot open the database in '{variable}': {error}"),
        )
    }

    /// Whether the connection stays on this machine, where it needs no encryption.
    fn is_local(config: &Config) -> bool {
        let addresses = config.get_hostaddrs();
        if !addresses.is_empty() {
            return addresses.iter().all(IpAddr::is_loopback);
        }
        config.get_hosts().iter().all(|host| match host {
            Host::Tcp(name) => {
                name == "localhost"
                    || name
                        .parse()
                        .is_ok_and(|address: IpAddr| address.is_loopback())
            }
            #[cfg(unix)]
            Host::Unix(_) => true,
        })
    }

    fn connector() -> Result<MakeRustlsConnect, String> {
        let mut roots = rustls::RootCertStore::empty();
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
        // Model requests use ring too. The provider that rustls prefers needs a C toolchain to build.
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|error| error.to_string())?
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(MakeRustlsConnect::new(config))
    }

    /// The message of the server, or each cause of an error that has none.
    fn describe(error: &postgres::Error) -> String {
        if let Some(error) = error.as_db_error() {
            let hint = error.hint().map(|hint| format!("; {hint}"));
            return format!("{}{}", error.message(), hint.unwrap_or_default());
        }
        let mut text = error.to_string();
        let mut cause = error.source();
        while let Some(error) = cause {
            let more = error.to_string();
            if !text.contains(&more) {
                text.push_str(&format!(": {more}"));
            }
            cause = error.source();
        }
        text
    }
}
