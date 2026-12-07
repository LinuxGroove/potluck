//! The little of `ureq` that `share.rs` uses, for the browser build: a page
//! can't make these blocking calls (and the market and game server don't
//! answer cross-origin requests yet), so every call says it's offline and the
//! game carries on as it does with no network.

use std::fmt;
use std::time::Duration;

#[derive(Debug)]
pub struct Error;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the browser build is offline for now")
    }
}

pub struct ConfigBuilder;

impl ConfigBuilder {
    pub fn timeout_global(self, _t: Option<Duration>) -> Self {
        self
    }
    pub fn http_status_as_error(self, _on: bool) -> Self {
        self
    }
    pub fn build(self) -> Config {
        Config
    }
}

pub struct Config;

#[derive(Clone)]
pub struct Agent;

impl From<Config> for Agent {
    fn from(_: Config) -> Agent {
        Agent
    }
}

impl Agent {
    pub fn config_builder() -> ConfigBuilder {
        ConfigBuilder
    }
    pub fn get(&self, _url: impl AsRef<str>) -> Request {
        Request
    }
    pub fn post(&self, _url: impl AsRef<str>) -> Request {
        Request
    }
}

pub struct Request;

impl Request {
    pub fn header(self, _k: &str, _v: impl AsRef<str>) -> Self {
        self
    }
    pub fn call(self) -> Result<Response, Error> {
        Err(Error)
    }
    pub fn send(self, _body: impl AsRef<[u8]>) -> Result<Response, Error> {
        Err(Error)
    }
}

pub struct Status(u16);

impl Status {
    pub fn as_u16(&self) -> u16 {
        self.0
    }
}

pub struct Response;

impl Response {
    pub fn status(&self) -> Status {
        Status(0)
    }
    pub fn body_mut(&mut self) -> Body {
        Body
    }
}

pub struct Body;

impl Body {
    pub fn read_to_string(&mut self) -> Result<String, Error> {
        Err(Error)
    }
    pub fn with_config(&mut self) -> BodyReader {
        BodyReader
    }
}

pub struct BodyReader;

impl BodyReader {
    pub fn limit(self, _n: u64) -> Self {
        self
    }
    pub fn read_to_vec(self) -> Result<Vec<u8>, Error> {
        Err(Error)
    }
}
