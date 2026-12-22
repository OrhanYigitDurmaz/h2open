//! The h2open server: logging in and out, and the catalog. No GPUI here. Calls block, so the
//! views run them on the background executor.

use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use ureq::Agent;

use crate::catalog::{Product, parse_catalog};

/// Where the server is when `H2OPEN_SERVER_URL` is not set: this computer.
const DEFAULT_SERVER_URL: &str = "http://127.0.0.1:8000";

/// The server's limit on `client_name`.
const MAX_CLIENT_NAME: usize = 100;

/// Covers a whole request, answer included.
const TIMEOUT: Duration = Duration::from_secs(10);

/// Ending a login is not worth waiting longer for, as quitting waits for it.
const LOGOUT_TIMEOUT: Duration = Duration::from_secs(3);

/// Bounds what is read from one answer.
const MAX_BODY: u64 = 16 << 20;

/// The account behind a login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct User {
    pub username: String,
    pub name: String,
    /// "admin", "staff", "driver".
    pub roles: Vec<String>,
}

/// Proof of a login. It has no `Debug`, so it cannot end up in a log.
pub struct Token(String);

/// Why logging in did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginError {
    /// The server refused the username or password (it never says which), or
    /// the account is locked.
    Refused,
    /// No answer at all: refused, timed out, DNS, TLS...
    Unreachable,
    /// The server answered something unexpected, with this HTTP status.
    Server(u16),
}

impl fmt::Display for LoginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused => {
                f.write_str("Wrong username or password. After several failed tries the account is locked for a while.")
            }
            Self::Unreachable => f.write_str("The h2open server cannot be reached. Check the network and try again."),
            Self::Server(status) => write!(f, "The h2open server answered {status}."),
        }
    }
}

impl std::error::Error for LoginError {}

/// Why a call after logging in did not work. The text is for the counter, so
/// it is in Turkish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiError {
    /// The login expired or was ended: log in again.
    LoggedOut,
    /// No answer at all.
    Unreachable,
    /// The server answered something unexpected, with this HTTP status.
    Server(u16),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LoggedOut => f.write_str("Oturumun süresi doldu"),
            Self::Unreachable => f.write_str("Sunucuya ulaşılamıyor"),
            Self::Server(status) => write!(f, "Sunucudan beklenmeyen yanıt ({status})"),
        }
    }
}

impl std::error::Error for ApiError {}

/// A connection to the server. It keeps the login's token: the views never
/// see it.
pub struct Client {
    base_url: String,
    agent: Agent,
    token: Mutex<Option<Token>>,
}

impl Client {
    /// The server at `H2OPEN_SERVER_URL`, or on this computer.
    pub fn from_environment() -> Self {
        let url = std::env::var("H2OPEN_SERVER_URL").unwrap_or_default();
        Self::new(if url.trim().is_empty() {
            DEFAULT_SERVER_URL
        } else {
            &url
        })
    }

    pub fn new(base_url: &str) -> Self {
        let agent = Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            // Statuses are read here, not turned into errors.
            .http_status_as_error(false)
            // The API never redirects; a password must not follow one elsewhere.
            .max_redirects(0)
            .max_redirects_will_error(false)
            // The server is on the shop's own network.
            .proxy(None)
            .build()
            .into();
        Self {
            base_url: base_url.trim().trim_end_matches('/').to_owned(),
            agent,
            token: Mutex::new(None),
        }
    }

    /// Logs in and keeps the token for the calls after it.
    pub fn login(&self, username: &str, password: &str) -> Result<User, LoginError> {
        let body = login_body(username, password, &client_name());
        let mut answer = self
            .agent
            .post(format!("{}/auth/login", self.base_url))
            .header("Accept", "application/json")
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .map_err(|_| LoginError::Unreachable)?;
        let status = answer.status().as_u16();
        check_login_status(status)?;
        let body = read_body(&mut answer).ok_or(LoginError::Unreachable)?;
        // A 2xx answer that is not a login result.
        let (token, user) = parse_session(&body).ok_or(LoginError::Server(status))?;
        *self.lock() = Some(token);
        Ok(user)
    }

    /// The products on offer, with their prices and deposits.
    pub fn catalog(&self) -> Result<Vec<Product>, ApiError> {
        let container_types = self.get("/catalog/container-types")?;
        let products = self.get("/catalog/products")?;
        parse_catalog(&container_types, &products).ok_or(ApiError::Server(200))
    }

    fn get(&self, path: &str) -> Result<Vec<u8>, ApiError> {
        let bearer = match &*self.lock() {
            Some(token) => format!("Bearer {}", token.0),
            None => return Err(ApiError::LoggedOut),
        };
        let mut answer = self
            .agent
            .get(format!("{}{path}", self.base_url))
            .header("Accept", "application/json")
            .header("Authorization", bearer)
            .call()
            .map_err(|_| ApiError::Unreachable)?;
        match answer.status().as_u16() {
            200..=299 => read_body(&mut answer).ok_or(ApiError::Unreachable),
            401 => Err(ApiError::LoggedOut),
            status => Err(ApiError::Server(status)),
        }
    }

    /// Forgets the login. Hand the token to [`Self::end_login`], so the server
    /// forgets it too.
    pub fn take_token(&self) -> Option<Token> {
        self.lock().take()
    }

    /// Ends a login on the server. A failure is ignored: the app has forgotten
    /// the token either way, and the server expires it in time.
    pub fn end_login(&self, token: &Token) {
        let _ = self
            .agent
            .post(format!("{}/auth/logout", self.base_url))
            .header("Authorization", format!("Bearer {}", token.0))
            .config()
            .timeout_global(Some(LOGOUT_TIMEOUT))
            .build()
            .send_empty();
    }

    /// The token is replaced whole, so a panic elsewhere cannot leave it half
    /// written.
    fn lock(&self) -> MutexGuard<'_, Option<Token>> {
        self.token.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `None` if the connection broke, or for more than any answer needs.
fn read_body(answer: &mut ureq::http::Response<ureq::Body>) -> Option<Vec<u8>> {
    answer.body_mut().with_config().limit(MAX_BODY).read_to_vec().ok()
}

/// This computer's name, shown in the user's list of logins.
fn client_name() -> String {
    gethostname::gethostname()
        .to_string_lossy()
        .trim()
        .chars()
        .take(MAX_CLIENT_NAME)
        .collect()
}

fn login_body(username: &str, password: &str, client_name: &str) -> Value {
    json!({
        "username": username,
        "password": password,
        "platform": "desktop",
        "client_name": (!client_name.is_empty()).then_some(client_name),
    })
}

/// 401 is a wrong username or password, or a locked account; 422 is a password
/// longer than any valid one, so it is the same to the user.
fn check_login_status(status: u16) -> Result<(), LoginError> {
    match status {
        200..=299 => Ok(()),
        401 | 422 => Err(LoginError::Refused),
        _ => Err(LoginError::Server(status)),
    }
}

/// Reads a login result. It comes from the network, so anything may arrive:
/// without a token and a username it is `None`, and other fields of the wrong
/// type read as missing.
fn parse_session(body: &[u8]) -> Option<(Token, User)> {
    let body: Value = serde_json::from_slice(body).ok()?;
    let text = |value: &Value| value.as_str().filter(|text| !text.is_empty()).map(str::to_owned);
    let token = text(&body["token"])?;
    let user = &body["user"];
    let username = text(&user["username"])?;
    let roles = user["roles"].as_array().map(Vec::as_slice).unwrap_or_default();
    Some((
        Token(token),
        User {
            name: text(&user["name"]).unwrap_or_else(|| username.clone()),
            username,
            roles: roles.iter().filter_map(text).collect(),
        },
    ))
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};

    use super::*;

    const SESSION: &str = r#"{"token":"tok","user":{"username":"ayse","name":"Ayşe Kaya","roles":["staff"]}}"#;

    /// Answers one request per entry of `answers`, then hands back the requests.
    fn fake_server(answers: Vec<(&'static str, &'static str)>) -> (Client, JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let client = Client::new(&format!("http://{}/", listener.local_addr().expect("an address")));
        let server = thread::spawn(move || {
            answers
                .into_iter()
                .map(|(status, body)| {
                    let (mut stream, _) = listener.accept().expect("a request");
                    let request = read_request(&mut stream);
                    write!(
                        stream,
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .expect("the answer is sent");
                    request
                })
                .collect()
        });
        (client, server)
    }

    fn read_request(stream: &mut impl std::io::Read) -> String {
        let mut request = Vec::new();
        let mut chunk = [0; 1024];
        loop {
            let text = String::from_utf8_lossy(&request).into_owned();
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let length = head
                    .lines()
                    .filter_map(|line| line.split_once(':'))
                    .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                    .map_or(0, |(_, value)| value.trim().parse().expect("a length"));
                if body.len() >= length {
                    return text;
                }
            }
            let read = stream.read(&mut chunk).expect("the request is readable");
            assert!(read > 0, "the request ended early");
            request.extend_from_slice(&chunk[..read]);
        }
    }

    #[test]
    fn logging_in_keeps_the_token_and_logging_out_sends_it_once() {
        let (client, server) = fake_server(vec![("200 OK", SESSION), ("204 No Content", "")]);
        let user = client.login("ayse", "pw").expect("logged in");
        assert_eq!(user.name, "Ayşe Kaya");
        let token = client.take_token().expect("a token");
        assert!(client.take_token().is_none());
        client.end_login(&token);

        let requests = server.join().expect("the server ran");
        assert!(requests[0].starts_with("POST /auth/login HTTP/1.1\r\n"));
        assert!(requests[0].contains(r#""username":"ayse""#));
        assert!(requests[1].starts_with("POST /auth/logout HTTP/1.1\r\n"));
        assert!(requests[1].to_lowercase().contains("authorization: bearer tok\r\n"));
    }

    #[test]
    fn the_catalog_is_asked_for_with_the_token() {
        let product = r#"[{"id":"1","name":"Erikli 19L","price":{"amount":"180.00","currency":"TRY"}}]"#;
        let (client, server) = fake_server(vec![("200 OK", SESSION), ("200 OK", "[]"), ("200 OK", product)]);
        assert_eq!(client.catalog(), Err(ApiError::LoggedOut));
        client.login("ayse", "pw").expect("logged in");
        assert_eq!(client.catalog().expect("a catalog")[0].price, Some(18_000));

        let requests = server.join().expect("the server ran");
        assert!(requests[1].starts_with("GET /catalog/container-types HTTP/1.1\r\n"));
        assert!(requests[2].starts_with("GET /catalog/products HTTP/1.1\r\n"));
        assert!(requests[2].to_lowercase().contains("authorization: bearer tok\r\n"));
    }

    #[test]
    fn a_login_the_server_ended_is_told_apart_from_a_failure() {
        let (client, server) = fake_server(vec![
            ("200 OK", SESSION),
            ("401 Unauthorized", ""),
            ("500 Internal Server Error", ""),
        ]);
        client.login("ayse", "pw").expect("logged in");
        assert_eq!(client.catalog(), Err(ApiError::LoggedOut));
        assert_eq!(client.catalog(), Err(ApiError::Server(500)));
        server.join().expect("the server ran");
        assert_eq!(client.catalog(), Err(ApiError::Unreachable));
    }

    #[test]
    fn a_refused_login_keeps_no_token() {
        let (client, server) = fake_server(vec![("401 Unauthorized", r#"{"code":"unauthenticated"}"#)]);
        assert_eq!(client.login("ayse", "wrong"), Err(LoginError::Refused));
        assert!(client.take_token().is_none());
        server.join().expect("the server ran");
    }

    #[test]
    fn a_redirect_is_not_followed_with_the_password() {
        let (client, server) = fake_server(vec![("307 Temporary Redirect\r\nLocation: /elsewhere", "")]);
        assert_eq!(client.login("ayse", "pw"), Err(LoginError::Server(307)));
        server.join().expect("the server ran");
    }

    #[test]
    fn an_answer_that_is_not_a_login_is_a_server_failure() {
        let (client, server) = fake_server(vec![("200 OK", "<html>")]);
        assert_eq!(client.login("ayse", "pw"), Err(LoginError::Server(200)));
        server.join().expect("the server ran");
    }

    #[test]
    fn a_server_that_is_not_there_is_unreachable() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let url = format!("http://{}", listener.local_addr().expect("an address"));
        drop(listener);
        assert_eq!(Client::new(&url).login("ayse", "pw"), Err(LoginError::Unreachable));
        assert_eq!(
            Client::new("not a url").login("ayse", "pw"),
            Err(LoginError::Unreachable)
        );
    }

    #[test]
    fn statuses_map_to_what_the_user_is_told() {
        assert_eq!(check_login_status(204), Ok(()));
        assert_eq!(check_login_status(401), Err(LoginError::Refused));
        assert_eq!(check_login_status(422), Err(LoginError::Refused));
        assert_eq!(check_login_status(500), Err(LoginError::Server(500)));
        assert!(LoginError::Server(502).to_string().contains("502"));
    }

    #[test]
    fn the_login_body_is_what_the_server_expects() {
        let body = login_body("ayse", "pw", "kasa-1");
        assert_eq!(
            body,
            json!({"username": "ayse", "password": "pw", "platform": "desktop", "client_name": "kasa-1"})
        );
        assert_eq!(login_body("ayse", "pw", "")["client_name"], Value::Null);
    }

    #[test]
    fn slashes_and_spaces_around_the_address_are_dropped() {
        assert_eq!(Client::new(" http://pos:8000// ").base_url, "http://pos:8000");
    }

    #[test]
    fn a_session_needs_a_token_and_a_username() {
        let user = |body: &str| parse_session(body.as_bytes()).map(|(_, user)| user);
        assert_eq!(user(SESSION).expect("a user").roles, ["staff"]);
        // No name: the username stands in. Garbage roles are skipped.
        let bare = user(r#"{"token":"t","user":{"username":"ayse","name":null,"roles":["admin",7,""]}}"#);
        assert_eq!(
            bare,
            Some(User {
                username: "ayse".into(),
                name: "ayse".into(),
                roles: vec!["admin".into()]
            })
        );
        for body in [
            "",
            "null",
            "[]",
            "7",
            "{}",
            r#"{"token":"t"}"#,
            r#"{"token":"","user":{"username":"a"}}"#,
            r#"{"token":1,"user":{"username":"a"}}"#,
            r#"{"token":"t","user":"ayse"}"#,
            r#"{"token":"t","user":{"username":""}}"#,
        ] {
            assert_eq!(user(body), None, "{body}");
        }
        assert!(parse_session(&[0xff, 0xfe]).is_none());
    }
}
