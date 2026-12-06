//! A stand-in for the part of mlua's API that Potluck uses, for the web build.
//!
//! Luau is C++ and needs a C library and C++ library that `wasm32-unknown-unknown`
//! doesn't have, so in the browser creations don't run. Everything here compiles
//! the way mlua does and fails the way a Lua error does ("creations can't run in
//! the browser yet"), so the game's own code is the same on every platform: a
//! creation that fails to load is left out, as one with a typo is.
#![allow(clippy::all, unused_variables, dead_code)]

use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

pub type Result<T> = std::result::Result<T, Error>;
pub type Integer = i64;
pub type Number = f64;

const NONE: &str = "creations can't run in the browser yet";

#[derive(Debug, Clone)]
pub enum Error {
    RuntimeError(std::string::String),
    SyntaxError { message: std::string::String, incomplete_input: bool },
    MemoryError(std::string::String),
    CallbackError { traceback: std::string::String, cause: Arc<Error> },
    ExternalError(Arc<dyn std::error::Error + Send + Sync>),
}

impl Error {
    pub fn runtime(s: impl fmt::Display) -> Error {
        Error::RuntimeError(s.to_string())
    }
    pub fn external<E: Into<Box<dyn std::error::Error + Send + Sync>>>(e: E) -> Error {
        Error::ExternalError(Arc::from(e.into()))
    }
}

fn none<T>() -> Result<T> {
    Err(Error::RuntimeError(NONE.into()))
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::RuntimeError(s) | Error::MemoryError(s) => f.write_str(s),
            Error::SyntaxError { message, .. } => f.write_str(message),
            Error::CallbackError { cause, .. } => cause.fmt(f),
            Error::ExternalError(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

pub trait IntoLua: Sized {}
impl<T> IntoLua for T {}
pub trait FromLua: Sized {}
impl<T> FromLua for T {}
pub trait IntoLuaMulti: Sized {}
impl<T> IntoLuaMulti for T {}
pub trait FromLuaMulti: Sized {}
impl<T> FromLuaMulti for T {}

/// A Lua string.
#[derive(Debug, Clone, PartialEq)]
pub struct LuaStr(std::string::String);
pub use LuaStr as String;

impl LuaStr {
    pub fn to_str(&self) -> Result<std::string::String> {
        Ok(self.0.clone())
    }
    pub fn to_string_lossy(&self) -> std::string::String {
        self.0.clone()
    }
    pub fn as_bytes(&self) -> Vec<u8> {
        self.0.as_bytes().to_vec()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vector([f32; 3]);

impl Vector {
    pub fn new(x: f32, y: f32, z: f32) -> Vector {
        Vector([x, y, z])
    }
    pub fn x(&self) -> f32 {
        self.0[0]
    }
    pub fn y(&self) -> f32 {
        self.0[1]
    }
    pub fn z(&self) -> f32 {
        self.0[2]
    }
}

#[derive(Debug, Clone, Default)]
pub enum Value {
    #[default]
    Nil,
    Boolean(bool),
    Integer(Integer),
    Number(Number),
    Vector(Vector),
    String(LuaStr),
    Table(Table),
    Function(Function),
    Thread(Thread),
}

impl Value {
    pub fn is_nil(&self) -> bool {
        matches!(self, Value::Nil)
    }
    pub fn as_string(&self) -> Option<&LuaStr> {
        if let Value::String(s) = self { Some(s) } else { None }
    }
    pub fn as_boolean(&self) -> Option<bool> {
        if let Value::Boolean(b) = self { Some(*b) } else { None }
    }
    pub fn as_table(&self) -> Option<&Table> {
        if let Value::Table(t) = self { Some(t) } else { None }
    }
    pub fn as_function(&self) -> Option<&Function> {
        if let Value::Function(f) = self { Some(f) } else { None }
    }
    pub fn as_number(&self) -> Option<Number> {
        match self {
            Value::Number(n) => Some(*n),
            Value::Integer(n) => Some(*n as Number),
            _ => None,
        }
    }
    pub fn as_integer(&self) -> Option<Integer> {
        if let Value::Integer(n) = self { Some(*n) } else { None }
    }
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Nil => "nil",
            Value::Boolean(_) => "boolean",
            Value::Integer(_) | Value::Number(_) => "number",
            Value::Vector(_) => "vector",
            Value::String(_) => "string",
            Value::Table(_) => "table",
            Value::Function(_) => "function",
            Value::Thread(_) => "thread",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct MultiValue(Vec<Value>);

impl MultiValue {
    pub fn new() -> MultiValue {
        MultiValue(Vec::new())
    }
    pub fn from_vec(v: Vec<Value>) -> MultiValue {
        MultiValue(v)
    }
    pub fn into_vec(self) -> Vec<Value> {
        self.0
    }
}

impl Deref for MultiValue {
    type Target = Vec<Value>;
    fn deref(&self) -> &Vec<Value> {
        &self.0
    }
}
impl DerefMut for MultiValue {
    fn deref_mut(&mut self) -> &mut Vec<Value> {
        &mut self.0
    }
}
impl IntoIterator for MultiValue {
    type Item = Value;
    type IntoIter = std::vec::IntoIter<Value>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
impl FromIterator<Value> for MultiValue {
    fn from_iter<I: IntoIterator<Item = Value>>(i: I) -> Self {
        MultiValue(i.into_iter().collect())
    }
}

#[derive(Debug, Clone)]
pub struct Variadic<T>(Vec<T>);

impl<T> Deref for Variadic<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Vec<T> {
        &self.0
    }
}
impl<T> DerefMut for Variadic<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        &mut self.0
    }
}
impl<T> FromIterator<T> for Variadic<T> {
    fn from_iter<I: IntoIterator<Item = T>>(i: I) -> Self {
        Variadic(i.into_iter().collect())
    }
}
impl<T> IntoIterator for Variadic<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Table;

impl Table {
    pub fn get<V>(&self, key: impl IntoLua) -> Result<V> {
        none()
    }
    pub fn set(&self, key: impl IntoLua, value: impl IntoLua) -> Result<()> {
        none()
    }
    pub fn raw_get<V>(&self, key: impl IntoLua) -> Result<V> {
        none()
    }
    pub fn raw_set(&self, key: impl IntoLua, value: impl IntoLua) -> Result<()> {
        none()
    }
    pub fn push(&self, value: impl IntoLua) -> Result<()> {
        none()
    }
    pub fn contains_key(&self, key: impl IntoLua) -> Result<bool> {
        none()
    }
    pub fn len(&self) -> Result<i64> {
        none()
    }
    pub fn raw_len(&self) -> usize {
        0
    }
    pub fn is_empty(&self) -> bool {
        true
    }
    pub fn set_metatable(&self, m: Option<Table>) -> Result<()> {
        none()
    }
    pub fn metatable(&self) -> Option<Table> {
        None
    }
    pub fn pairs<K, V>(&self) -> std::vec::IntoIter<Result<(K, V)>> {
        Vec::new().into_iter()
    }
    pub fn sequence_values<V>(&self) -> std::vec::IntoIter<Result<V>> {
        Vec::new().into_iter()
    }
    pub fn call_method<R>(&self, name: &str, args: impl IntoLuaMulti) -> Result<R> {
        none()
    }
}

#[derive(Debug, Clone)]
pub struct Function;

impl Function {
    pub fn call<R>(&self, args: impl IntoLuaMulti) -> Result<R> {
        none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadStatus {
    Resumable,
    Running,
    Finished,
    Error,
}

pub mod thread {
    pub use super::ThreadStatus;
}

#[derive(Debug, Clone)]
pub struct Thread;

impl Thread {
    pub fn resume<R>(&self, args: impl IntoLuaMulti) -> Result<R> {
        none()
    }
    pub fn status(&self) -> ThreadStatus {
        ThreadStatus::Error
    }
}

pub enum VmState {
    Continue,
    Yield,
}

pub struct Chunk<'a>(PhantomData<&'a ()>);

impl<'a> Chunk<'a> {
    pub fn set_name(self, name: impl AsRef<str>) -> Self {
        self
    }
    pub fn exec(self) -> Result<()> {
        none()
    }
    pub fn eval<R>(self) -> Result<R> {
        none()
    }
    pub fn into_function(self) -> Result<Function> {
        none()
    }
}

pub struct Scope<'scope>(PhantomData<&'scope ()>);

impl<'scope> Scope<'scope> {
    pub fn create_function<F, A, R>(&self, f: F) -> Result<Function>
    where
        F: Fn(&Lua, A) -> Result<R> + 'scope,
    {
        Ok(Function)
    }
    pub fn create_function_mut<F, A, R>(&self, f: F) -> Result<Function>
    where
        F: FnMut(&Lua, A) -> Result<R> + 'scope,
    {
        Ok(Function)
    }
}

pub struct Lua;

impl Lua {
    pub fn new() -> Lua {
        Lua
    }
    pub fn globals(&self) -> Table {
        Table
    }
    pub fn create_table(&self) -> Result<Table> {
        Ok(Table)
    }
    pub fn create_table_from<K, V>(&self, iter: impl IntoIterator<Item = (K, V)>) -> Result<Table> {
        Ok(Table)
    }
    pub fn create_sequence_from<V>(&self, iter: impl IntoIterator<Item = V>) -> Result<Table> {
        Ok(Table)
    }
    pub fn create_string(&self, s: impl AsRef<[u8]>) -> Result<LuaStr> {
        none()
    }
    pub fn create_function<F, A, R>(&self, f: F) -> Result<Function>
    where
        F: Fn(&Lua, A) -> Result<R> + 'static,
    {
        Ok(Function)
    }
    pub fn create_thread(&self, f: Function) -> Result<Thread> {
        none()
    }
    pub fn coerce_string(&self, v: Value) -> Result<Option<LuaStr>> {
        none()
    }
    pub fn load<'a>(&self, code: impl AsRef<[u8]>) -> Chunk<'a> {
        Chunk(PhantomData)
    }
    pub fn scope<'env, R>(&self, f: impl for<'scope> FnOnce(&'scope Scope<'scope>) -> Result<R>) -> Result<R> {
        f(&Scope(PhantomData))
    }
    pub fn used_memory(&self) -> usize {
        0
    }
    pub fn set_memory_limit(&self, limit: usize) -> Result<usize> {
        Ok(0)
    }
    pub fn set_interrupt<F>(&self, f: F)
    where
        F: Fn(&Lua) -> Result<VmState> + 'static,
    {
    }
    pub fn sandbox(&self, on: bool) -> Result<()> {
        Ok(())
    }
}

#[allow(unused)]
fn _keep(_: BTreeMap<u8, u8>) {}
