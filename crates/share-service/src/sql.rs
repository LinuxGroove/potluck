//! The market's index in PostgreSQL, through a small synchronous handle
//! shaped like the parts of rusqlite the market was written against
//! (`execute`, `query_row`, `prepare(...).query_map`, `optional()`,
//! `params!`), so the market's code reads as before while every query runs
//! on PostgreSQL.
//!
//! One connection lives on a thread of its own; a call hands it a job and
//! waits for the answer. That keeps the old way of working (a call holds
//! `App::db()` for a moment and never across an await) and works from any
//! thread, inside a tokio runtime or not. Values cross as `Value`s, which
//! bind to whatever type a column has (integers to BIGINT, INT or BOOL,
//! text to TEXT or JSONB, ...) and read back from any of them, NUMERIC
//! sums included.

use std::error::Error as StdError;
use std::sync::mpsc;
use std::sync::Mutex;

use bytes::BytesMut;
use postgres::types::{to_sql_checked, FromSql, IsNull, ToSql, Type};
use postgres::{Client, NoTls};

/// A value going in or coming out.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

#[derive(Debug)]
pub enum Error {
    /// `query_row` found nothing (`optional()` turns this into `None`).
    QueryReturnedNoRows,
    Db(String),
    /// A column didn't hold what the code asked for.
    Conversion(String),
    /// The database's thread has gone.
    Gone,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::QueryReturnedNoRows => write!(f, "no rows"),
            Error::Db(e) => write!(f, "{e}"),
            Error::Conversion(e) => write!(f, "a column: {e}"),
            Error::Gone => write!(f, "the database connection has closed"),
        }
    }
}

impl StdError for Error {}

impl Error {
    /// Whether the database refused it for breaking a unique key.
    pub fn is_unique(&self) -> bool {
        matches!(self, Error::Db(e) if e.contains("duplicate key"))
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

fn db_err(e: postgres::Error) -> Error {
    match e.as_db_error() {
        Some(d) => Error::Db(format!("{}: {}{}", d.code().code(), d.message(), d.detail().map(|x| format!(" ({x})")).unwrap_or_default())),
        None => Error::Db(e.to_string()),
    }
}

// ---------- values in ----------

pub trait ToValue {
    fn to_value(&self) -> Value;
}

macro_rules! ints {
    ($($t:ty),*) => { $(impl ToValue for $t { fn to_value(&self) -> Value { Value::Int(*self as i64) } })* };
}
ints!(i64, i32, i16, u32, u16, u8, u64, usize, isize);

impl ToValue for bool {
    fn to_value(&self) -> Value {
        Value::Int(*self as i64)
    }
}
impl ToValue for f64 {
    fn to_value(&self) -> Value {
        Value::Real(*self)
    }
}
impl ToValue for f32 {
    fn to_value(&self) -> Value {
        Value::Real(*self as f64)
    }
}
impl ToValue for str {
    fn to_value(&self) -> Value {
        Value::Text(self.to_string())
    }
}
impl ToValue for String {
    fn to_value(&self) -> Value {
        Value::Text(self.clone())
    }
}
impl ToValue for [u8] {
    fn to_value(&self) -> Value {
        Value::Blob(self.to_vec())
    }
}
impl ToValue for Vec<u8> {
    fn to_value(&self) -> Value {
        Value::Blob(self.clone())
    }
}
impl ToValue for Value {
    fn to_value(&self) -> Value {
        self.clone()
    }
}
impl<T: ToValue + ?Sized> ToValue for &T {
    fn to_value(&self) -> Value {
        (**self).to_value()
    }
}
impl<T: ToValue> ToValue for Option<T> {
    fn to_value(&self) -> Value {
        match self {
            Some(v) => v.to_value(),
            None => Value::Null,
        }
    }
}

/// The ways a query's parameters are written: `params![a, b]`, `[a, b]`,
/// `()` or a slice.
pub trait Params {
    fn values(self) -> Vec<Value>;
}

impl Params for () {
    fn values(self) -> Vec<Value> {
        vec![]
    }
}
impl Params for &[&dyn ToValue] {
    fn values(self) -> Vec<Value> {
        self.iter().map(|v| v.to_value()).collect()
    }
}
impl<const N: usize> Params for &[&dyn ToValue; N] {
    fn values(self) -> Vec<Value> {
        self.iter().map(|v| v.to_value()).collect()
    }
}
// `[]` alone has to name its type, so arrays of each length get their own
// impl, as rusqlite does it.
impl Params for [&dyn ToValue; 0] {
    fn values(self) -> Vec<Value> {
        vec![]
    }
}
macro_rules! arrays {
    ($($n:literal),*) => { $(impl<T: ToValue> Params for [T; $n] {
        fn values(self) -> Vec<Value> {
            self.iter().map(|v| v.to_value()).collect()
        }
    })* };
}
arrays!(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16);
// Tuples of mixed types, as rusqlite takes them.
macro_rules! tuples {
    ($(($($t:ident $i:tt),+)),*) => { $(impl<$($t: ToValue),+> Params for ($($t,)+) {
        fn values(self) -> Vec<Value> {
            vec![$(self.$i.to_value()),+]
        }
    })* };
}
tuples!((A 0), (A 0, B 1), (A 0, B 1, C 2), (A 0, B 1, C 2, D 3), (A 0, B 1, C 2, D 3, E 4), (A 0, B 1, C 2, D 3, E 4, F 5), (A 0, B 1, C 2, D 3, E 4, F 5, G 6), (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7));
impl Params for Vec<Value> {
    fn values(self) -> Vec<Value> {
        self
    }
}

#[macro_export]
macro_rules! sql_params {
    () => { &[] as &[&dyn $crate::sql::ToValue] };
    ($($v:expr),+ $(,)?) => { &[$(&$v as &dyn $crate::sql::ToValue),+] as &[&dyn $crate::sql::ToValue] };
}
pub use crate::sql_params as params;

impl ToSql for Value {
    fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> std::result::Result<IsNull, Box<dyn StdError + Sync + Send>> {
        match self {
            Value::Null => Ok(IsNull::Yes),
            Value::Int(i) => match *ty {
                Type::INT8 => i.to_sql(ty, out),
                Type::INT4 => (*i as i32).to_sql(ty, out),
                Type::INT2 => (*i as i16).to_sql(ty, out),
                Type::BOOL => (*i != 0).to_sql(ty, out),
                Type::FLOAT8 => (*i as f64).to_sql(ty, out),
                Type::FLOAT4 => (*i as f32).to_sql(ty, out),
                Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME | Type::UNKNOWN => i.to_string().to_sql(&Type::TEXT, out),
                _ => Err(format!("an integer can't go in a {ty} column").into()),
            },
            Value::Real(r) => match *ty {
                Type::FLOAT8 => r.to_sql(ty, out),
                Type::FLOAT4 => (*r as f32).to_sql(ty, out),
                Type::INT8 => (*r as i64).to_sql(ty, out),
                Type::INT4 => (*r as i32).to_sql(ty, out),
                Type::TEXT | Type::VARCHAR | Type::UNKNOWN => r.to_string().to_sql(&Type::TEXT, out),
                _ => Err(format!("a number can't go in a {ty} column").into()),
            },
            Value::Text(s) => match *ty {
                Type::JSONB => {
                    out.extend_from_slice(&[1]);
                    out.extend_from_slice(s.as_bytes());
                    Ok(IsNull::No)
                }
                Type::INT8 => s.parse::<i64>().map_err(|e| e.to_string())?.to_sql(ty, out),
                Type::INT4 => s.parse::<i32>().map_err(|e| e.to_string())?.to_sql(ty, out),
                Type::BYTEA => s.as_bytes().to_sql(ty, out),
                _ => {
                    out.extend_from_slice(s.as_bytes());
                    Ok(IsNull::No)
                }
            },
            Value::Blob(b) => match *ty {
                Type::BYTEA => b.as_slice().to_sql(ty, out),
                _ => {
                    out.extend_from_slice(b);
                    Ok(IsNull::No)
                }
            },
        }
    }
    fn accepts(_: &Type) -> bool {
        true
    }
    to_sql_checked!();
}

// ---------- values out ----------

/// NUMERIC in PostgreSQL's binary form, as a float (sums and averages).
fn numeric(raw: &[u8]) -> f64 {
    if raw.len() < 8 {
        return 0.0;
    }
    let n = i16::from_be_bytes([raw[0], raw[1]]) as usize;
    let weight = i16::from_be_bytes([raw[2], raw[3]]) as i32;
    let sign = u16::from_be_bytes([raw[4], raw[5]]);
    let mut v = 0.0f64;
    for i in 0..n {
        let at = 8 + i * 2;
        if at + 1 >= raw.len() {
            break;
        }
        let d = i16::from_be_bytes([raw[at], raw[at + 1]]) as f64;
        v += d * 10000f64.powi(weight - i as i32);
    }
    if sign == 0x4000 {
        -v
    } else if sign == 0xC000 {
        f64::NAN
    } else {
        v
    }
}

impl<'a> FromSql<'a> for Value {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> std::result::Result<Self, Box<dyn StdError + Sync + Send>> {
        Ok(match *ty {
            Type::INT8 => Value::Int(i64::from_sql(ty, raw)?),
            Type::INT4 => Value::Int(i32::from_sql(ty, raw)? as i64),
            Type::INT2 => Value::Int(i16::from_sql(ty, raw)? as i64),
            Type::OID => Value::Int(u32::from_sql(ty, raw)? as i64),
            Type::BOOL => Value::Int(bool::from_sql(ty, raw)? as i64),
            Type::FLOAT8 => Value::Real(f64::from_sql(ty, raw)?),
            Type::FLOAT4 => Value::Real(f32::from_sql(ty, raw)? as f64),
            Type::NUMERIC => {
                let f = numeric(raw);
                if f.fract() == 0.0 && f.abs() < 9.0e15 { Value::Int(f as i64) } else { Value::Real(f) }
            }
            Type::BYTEA => Value::Blob(raw.to_vec()),
            Type::JSONB => Value::Text(String::from_utf8_lossy(raw.get(1..).unwrap_or(&[])).to_string()),
            _ => Value::Text(String::from_utf8_lossy(raw).to_string()),
        })
    }
    fn from_sql_null(_: &Type) -> std::result::Result<Self, Box<dyn StdError + Sync + Send>> {
        Ok(Value::Null)
    }
    fn accepts(_: &Type) -> bool {
        true
    }
}

pub trait FromValue: Sized {
    fn from_value(v: &Value) -> Result<Self>;
}

fn wrong(v: &Value, want: &str) -> Error {
    Error::Conversion(format!("wanted {want}, found {v:?}"))
}

macro_rules! from_ints {
    ($($t:ty),*) => { $(impl FromValue for $t {
        fn from_value(v: &Value) -> Result<Self> {
            match v {
                Value::Int(i) => <$t>::try_from(*i).map_err(|_| wrong(v, stringify!($t))),
                Value::Real(r) => Ok(*r as $t),
                _ => Err(wrong(v, stringify!($t))),
            }
        }
    })* };
}
from_ints!(i64, i32, i16, u32, u16, u8, u64, usize);

impl FromValue for bool {
    fn from_value(v: &Value) -> Result<Self> {
        match v {
            Value::Int(i) => Ok(*i != 0),
            _ => Err(wrong(v, "a yes or no")),
        }
    }
}
impl FromValue for f64 {
    fn from_value(v: &Value) -> Result<Self> {
        match v {
            Value::Real(r) => Ok(*r),
            Value::Int(i) => Ok(*i as f64),
            _ => Err(wrong(v, "a number")),
        }
    }
}
impl FromValue for f32 {
    fn from_value(v: &Value) -> Result<Self> {
        f64::from_value(v).map(|f| f as f32)
    }
}
impl FromValue for String {
    fn from_value(v: &Value) -> Result<Self> {
        match v {
            Value::Text(s) => Ok(s.clone()),
            Value::Int(i) => Ok(i.to_string()),
            Value::Real(r) => Ok(r.to_string()),
            Value::Blob(b) => String::from_utf8(b.clone()).map_err(|_| wrong(v, "text")),
            Value::Null => Err(wrong(v, "text")),
        }
    }
}
impl FromValue for Vec<u8> {
    fn from_value(v: &Value) -> Result<Self> {
        match v {
            Value::Blob(b) => Ok(b.clone()),
            Value::Text(s) => Ok(s.as_bytes().to_vec()),
            _ => Err(wrong(v, "bytes")),
        }
    }
}
impl FromValue for Value {
    fn from_value(v: &Value) -> Result<Self> {
        Ok(v.clone())
    }
}
impl<T: FromValue> FromValue for Option<T> {
    fn from_value(v: &Value) -> Result<Self> {
        match v {
            Value::Null => Ok(None),
            v => T::from_value(v).map(Some),
        }
    }
}

/// One row of an answer.
pub struct Row {
    values: Vec<Value>,
}

/// A column's number (rusqlite's name for it).
pub trait RowIndex {
    fn index(self) -> usize;
}

impl RowIndex for usize {
    fn index(self) -> usize {
        self
    }
}

impl Row {
    pub fn get<I: RowIndex, T: FromValue>(&self, i: I) -> Result<T> {
        let i = i.index();
        match self.values.get(i) {
            Some(v) => T::from_value(v),
            None => Err(Error::Conversion(format!("there's no column {i}"))),
        }
    }
    pub fn get_unwrap<I: RowIndex, T: FromValue>(&self, i: I) -> T {
        self.get(i).expect("a column")
    }
}

// ---------- the connection ----------

type Job = Box<dyn FnOnce(&mut Client) + Send>;

/// A connection, owned by a thread of its own.
pub struct Connection {
    jobs: Mutex<mpsc::Sender<Job>>,
}

/// SQL written with `?N` (SQLite's) or `$N` placeholders, as PostgreSQL
/// wants them. Text in quotes is left alone.
pub fn placeholders(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let mut quote: Option<char> = None;
    let mut chars = sql.chars().peekable();
    let mut next = 1;
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                out.push(c);
                if c == q {
                    quote = None;
                }
            }
            None if c == '\'' || c == '"' => {
                quote = Some(c);
                out.push(c);
            }
            None if c == '?' => {
                let mut digits = String::new();
                while let Some(d) = chars.peek().filter(|d| d.is_ascii_digit()) {
                    digits.push(*d);
                    chars.next();
                }
                if digits.is_empty() {
                    digits = next.to_string();
                    next += 1;
                }
                out.push('$');
                out.push_str(&digits);
            }
            None => out.push(c),
        }
    }
    out
}

impl Connection {
    /// Connects (`host=... user=... dbname=...` or a postgres:// address).
    pub fn open(conn: &str) -> Result<Connection> {
        let (tx, rx) = mpsc::channel::<Job>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<()>>();
        let conn = conn.to_string();
        std::thread::Builder::new()
            .name("potluck-share-db".into())
            .spawn(move || {
                let mut client = match Client::connect(&conn, NoTls) {
                    Ok(c) => {
                        let _ = ready_tx.send(Ok(()));
                        c
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(db_err(e)));
                        return;
                    }
                };
                while let Ok(job) = rx.recv() {
                    job(&mut client);
                }
            })
            .map_err(|e| Error::Db(e.to_string()))?;
        ready_rx.recv().map_err(|_| Error::Gone)??;
        Ok(Connection { jobs: Mutex::new(tx) })
    }

    fn run<R: Send + 'static>(&self, f: impl FnOnce(&mut Client) -> R + Send + 'static) -> Result<R> {
        let (tx, rx) = mpsc::channel();
        let job: Job = Box::new(move |c| {
            let _ = tx.send(f(c));
        });
        self.jobs.lock().unwrap_or_else(|e| e.into_inner()).send(job).map_err(|_| Error::Gone)?;
        rx.recv().map_err(|_| Error::Gone)
    }

    fn rows(&self, sql: &str, params: Vec<Value>) -> Result<Vec<Row>> {
        let sql = placeholders(sql);
        self.run(move |c| {
            let refs: Vec<&(dyn ToSql + Sync)> = params.iter().map(|v| v as &(dyn ToSql + Sync)).collect();
            let rows = c.query(sql.as_str(), &refs).map_err(db_err)?;
            Ok(rows.iter().map(|r| Row { values: (0..r.len()).map(|i| r.get::<_, Value>(i)).collect() }).collect())
        })?
    }

    /// Runs one statement; the rows it changed.
    pub fn execute<P: Params>(&self, sql: &str, params: P) -> Result<usize> {
        let sql = placeholders(sql);
        let params = params.values();
        self.run(move |c| {
            let refs: Vec<&(dyn ToSql + Sync)> = params.iter().map(|v| v as &(dyn ToSql + Sync)).collect();
            c.execute(sql.as_str(), &refs).map(|n| n as usize).map_err(db_err)
        })?
    }

    /// Several statements with no parameters.
    pub fn execute_batch(&self, sql: &str) -> Result<()> {
        let sql = sql.to_string();
        self.run(move |c| c.batch_execute(&sql).map_err(db_err))?
    }

    pub fn query_row<P: Params, T>(&self, sql: &str, params: P, f: impl FnOnce(&Row) -> Result<T>) -> Result<T> {
        match self.rows(sql, params.values())?.first() {
            Some(r) => f(r),
            None => Err(Error::QueryReturnedNoRows),
        }
    }

    /// Whether PostgreSQL takes a statement as written (parsed and planned
    /// against the tables, nothing run): the tests check every query this way.
    pub fn check(&self, sql: &str) -> Result<()> {
        let sql = placeholders(sql);
        self.run(move |c| c.prepare(&sql).map(|_| ()).map_err(db_err))?
    }

    pub fn prepare(&self, sql: &str) -> Result<Statement<'_>> {
        Ok(Statement { conn: self, sql: sql.to_string() })
    }

    pub fn prepare_cached(&self, sql: &str) -> Result<Statement<'_>> {
        self.prepare(sql)
    }

    /// A transaction, rolled back unless `commit` is called. Hold `App::db()`
    /// for its length, as the market does, so nothing else runs inside it.
    pub fn unchecked_transaction(&self) -> Result<Transaction<'_>> {
        self.execute_batch("BEGIN")?;
        Ok(Transaction { conn: self, done: false })
    }

    pub fn transaction(&mut self) -> Result<Transaction<'_>> {
        self.unchecked_transaction()
    }
}

pub struct Statement<'c> {
    conn: &'c Connection,
    sql: String,
}

impl Statement<'_> {
    pub fn query_map<P: Params, T, F: FnMut(&Row) -> Result<T>>(&mut self, params: P, f: F) -> Result<std::vec::IntoIter<Result<T>>> {
        let rows = self.conn.rows(&self.sql, params.values())?;
        Ok(rows.iter().map(f).collect::<Vec<_>>().into_iter())
    }
    pub fn query_row<P: Params, T>(&mut self, params: P, f: impl FnOnce(&Row) -> Result<T>) -> Result<T> {
        self.conn.query_row(&self.sql, params, f)
    }
    pub fn execute<P: Params>(&mut self, params: P) -> Result<usize> {
        self.conn.execute(&self.sql, params)
    }
    pub fn exists<P: Params>(&mut self, params: P) -> Result<bool> {
        Ok(!self.conn.rows(&self.sql, params.values())?.is_empty())
    }
}

pub struct Transaction<'c> {
    conn: &'c Connection,
    done: bool,
}

impl Transaction<'_> {
    pub fn commit(mut self) -> Result<()> {
        self.done = true;
        self.conn.execute_batch("COMMIT")
    }
}

impl std::ops::Deref for Transaction<'_> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.conn
    }
}

impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        if !self.done {
            let _ = self.conn.execute_batch("ROLLBACK");
        }
    }
}

/// `query_row(...).optional()`: nothing found is `None`, not an error.
pub trait OptionalExtension<T> {
    fn optional(self) -> Result<Option<T>>;
}

impl<T> OptionalExtension<T> for Result<T> {
    fn optional(self) -> Result<Option<T>> {
        match self {
            Ok(v) => Ok(Some(v)),
            Err(Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_become_numbered() {
        assert_eq!(placeholders("SELECT a FROM t WHERE x = ?1 AND y = ?2 OR z = '?3'"), "SELECT a FROM t WHERE x = $1 AND y = $2 OR z = '?3'");
        assert_eq!(placeholders("INSERT INTO t VALUES (?, ?)"), "INSERT INTO t VALUES ($1, $2)");
    }

    #[test]
    fn numeric_sums_read_back() {
        // 12345.6789: weight 1, digits 1, 2345, 6789
        let raw = [0, 3, 0, 1, 0, 0, 0, 4, 0, 1, 0x09, 0x29, 0x1a, 0x85];
        assert!((numeric(&raw) - 12345.6789).abs() < 1e-9);
    }
}
