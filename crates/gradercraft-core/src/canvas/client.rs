//! Talking to Canvas through its REST API: only what a grade needs. The
//! courses and assignments to choose from, `PUT` of one student's grade and
//! comment, and the three-step upload of a comment's file.
//!
//! The access token goes to the Canvas address the teacher entered and
//! nowhere else: not to a host a `Link` header or a redirect names, and not
//! to the file store uploads go to. Redirects are never followed, so a grade
//! that was redirected never counts as sent.

use crate::ai_setup::https_agent;
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

const TRIES: u32 = 4;
/// A longer pause than this is not worth waiting for; Canvas asks for seconds.
const LONGEST_PAUSE: Duration = Duration::from_secs(60);
/// 100 items a page: far more courses or assignments than anyone has.
const MOST_PAGES: usize = 200;
const LARGEST_REPLY: u64 = 16 * 1024 * 1024;

/// Why something with Canvas did not work, in words for the teacher (never
/// with the token).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CanvasError {
    /// What was entered cannot be used.
    #[error("{0}")]
    Invalid(String),
    /// It cannot be done now, or Canvas refused.
    #[error("{0}")]
    Refused(String),
}

fn refused<T>(message: impl Into<String>) -> Result<T, CanvasError> {
    Err(CanvasError::Refused(message.into()))
}

// ----- The network -----

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanvasBody {
    None,
    Form(Vec<(String, String)>),
    /// A `multipart/form-data` body: the fields, then the file.
    File {
        fields: Vec<(String, String)>,
        name: String,
        content: Vec<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasRequest {
    pub method: &'static str,
    pub url: String,
    /// Never shown or logged.
    pub token: Option<String>,
    pub body: CanvasBody,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CanvasReply {
    pub status: u16,
    pub location: Option<String>,
    pub link: Option<String>,
    pub retry_after: Option<String>,
    pub body: String,
}

impl CanvasReply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }
}

/// How requests leave this computer, so tests send none. An error says why
/// there was no reply, in the system's words.
pub trait CanvasWeb: Send + Sync {
    fn send(&self, request: &CanvasRequest) -> Result<CanvasReply, String>;
}

/// The real network.
pub struct SystemCanvasWeb(ureq::Agent);

impl Default for SystemCanvasWeb {
    fn default() -> Self {
        Self(https_agent())
    }
}

/// `text` as it is written in a form or a path.
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(byte).to_string()
            }
            byte => format!("%{byte:02X}"),
        })
        .collect()
}

impl CanvasBody {
    /// The content type and the bytes to send.
    fn written(&self) -> Option<(String, Vec<u8>)> {
        match self {
            Self::None => None,
            Self::Form(fields) => {
                let pairs: Vec<String> = fields
                    .iter()
                    .map(|(name, value)| format!("{}={}", encoded(name), encoded(value)))
                    .collect();
                Some((
                    "application/x-www-form-urlencoded".into(),
                    pairs.join("&").into_bytes(),
                ))
            }
            Self::File {
                fields,
                name,
                content,
            } => {
                let boundary = format!("gradercraft-{}", uuid::Uuid::new_v4().simple());
                // A quote or a line end would end the name early.
                let plain = |text: &str| text.replace(['"', '\r', '\n'], "_");
                let mut bytes = Vec::with_capacity(content.len() + 2048);
                for (name, value) in fields {
                    bytes.extend_from_slice(
                        format!(
                            "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{value}\r\n",
                            plain(name)
                        )
                        .as_bytes(),
                    );
                }
                bytes.extend_from_slice(
                    format!(
                        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\n\
                         Content-Type: application/pdf\r\n\r\n",
                        plain(name)
                    )
                    .as_bytes(),
                );
                bytes.extend_from_slice(content);
                bytes.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
                Some((format!("multipart/form-data; boundary={boundary}"), bytes))
            }
        }
    }
}

impl CanvasWeb for SystemCanvasWeb {
    fn send(&self, request: &CanvasRequest) -> Result<CanvasReply, String> {
        let limit = match request.body {
            CanvasBody::File { .. } => Duration::from_secs(300),
            _ => Duration::from_secs(45),
        };
        let mut building = ureq::http::Request::builder()
            .method(request.method)
            .uri(&request.url);
        if let Some(token) = &request.token {
            building = building.header("authorization", format!("Bearer {token}"));
        }
        let written = request.body.written();
        if let Some((kind, _)) = &written {
            building = building.header("content-type", kind);
        }
        // Why a request could not be built never repeats it: it holds the token.
        let asked = building
            .body(written.map(|(_, bytes)| bytes).unwrap_or_default())
            .map_err(|_| "the request could not be written".to_string())?;
        let asked = self
            .0
            .configure_request(asked)
            .timeout_global(Some(limit))
            .timeout_connect(Some(Duration::from_secs(10)))
            .build();
        let mut reply = self.0.run(asked).map_err(|e| e.to_string())?;
        let header = |name: &str| {
            let value = reply.headers().get(name)?;
            Some(value.to_str().ok()?.to_string())
        };
        let (location, link, retry_after) =
            (header("location"), header("link"), header("retry-after"));
        Ok(CanvasReply {
            status: reply.status().as_u16(),
            location,
            link,
            retry_after,
            body: reply
                .body_mut()
                .with_config()
                .limit(LARGEST_REPLY)
                .read_to_string()
                .map_err(|e| e.to_string())?,
        })
    }
}

// ----- Addresses -----

/// The address split into `scheme://host[:port]`, in lower case and without
/// the usual port, and what follows. `None` when it is not a web address.
fn split_address(url: &str) -> Option<(String, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_lowercase();
    let usual = match scheme.as_str() {
        "https" => "443",
        "http" => "80",
        _ => return None,
    };
    let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, Some(port)),
        _ => (authority, None),
    };
    let inner = host.strip_prefix('[').and_then(|h| h.strip_suffix(']'));
    let usable = match inner {
        Some(address) => address.parse::<std::net::Ipv6Addr>().is_ok(),
        None => {
            host.chars().any(|c| c.is_ascii_alphanumeric())
                && host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
        }
    };
    if !usable {
        return None;
    }
    let mut origin = format!("{scheme}://{}", host.to_lowercase());
    if let Some(port) = port.filter(|port| !port.is_empty() && *port != usual) {
        origin.push_str(&format!(":{}", port.parse::<u16>().ok()?));
    }
    Some((origin, path))
}

/// `host[:port]` of an address from [`canvas_address`].
pub fn host_of(address: &str) -> &str {
    address.split_once("://").map_or(address, |(_, host)| host)
}

/// Whether an origin may be used: HTTPS, or a Canvas on this computer (for
/// testing).
fn private(origin: &str) -> bool {
    let host = host_of(origin);
    origin.starts_with("https://")
        || ["localhost", "127.0.0.1", "[::1]"].iter().any(|local| {
            host.strip_prefix(local)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
        })
}

/// The Canvas address a teacher entered, as it is kept:
/// `school.instructure.com/courses/1` is `https://school.instructure.com`.
pub fn canvas_address(entered: &str) -> Result<String, CanvasError> {
    let text = entered.trim();
    if text.is_empty() {
        return Err(CanvasError::Invalid(
            "Enter your school's Canvas address.".into(),
        ));
    }
    let whole = if text.contains("://") {
        text.to_string()
    } else {
        format!("https://{text}")
    };
    let Some((origin, _)) = split_address(&whole) else {
        return Err(CanvasError::Invalid(format!(
            "\"{text}\" is not a web address."
        )));
    };
    if !private(&origin) {
        return Err(CanvasError::Invalid(
            "Canvas must be reached over https:// so the token stays private.".into(),
        ));
    }
    Ok(origin)
}

/// The address named `next` in a `Link` header.
fn next_link(header: &str) -> Option<String> {
    header.split(',').find_map(|part| {
        let (address, rest) = part.trim().strip_prefix('<')?.split_once('>')?;
        rest.split(';')
            .any(|item| item.trim().replace('"', "") == "rel=next")
            .then(|| address.to_string())
    })
}

// ----- Asking -----

/// A course to send grades to (the contract's `CanvasCourseInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CanvasCourse {
    pub id: i64,
    pub name: String,
    pub course_code: String,
}

/// An assignment to send grades to (the contract's `CanvasAssignmentInfo`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CanvasAssignment {
    pub id: i64,
    pub name: String,
    pub points_possible: Option<f64>,
}

/// One student's submission of one Canvas assignment.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    pub course_id: i64,
    pub assignment_id: i64,
    pub student_id: &'a str,
}

impl Place<'_> {
    fn path(&self) -> String {
        format!(
            "/api/v1/courses/{}/assignments/{}/submissions/sis_user_id:{}",
            self.course_id,
            self.assignment_id,
            encoded(self.student_id.trim())
        )
    }
}

pub struct CanvasClient<'a> {
    web: &'a dyn CanvasWeb,
    address: String,
    token: String,
    /// Waits before a retry; false when the work was stopped meanwhile.
    pause: &'a (dyn Fn(Duration) -> bool + Sync),
}

impl<'a> CanvasClient<'a> {
    /// `address` as [`canvas_address`] gives it.
    pub fn new(
        web: &'a dyn CanvasWeb,
        address: &str,
        token: &str,
        pause: &'a (dyn Fn(Duration) -> bool + Sync),
    ) -> Self {
        Self {
            web,
            address: address.to_string(),
            token: token.trim().to_string(),
            pause,
        }
    }

    /// `url` on the Canvas address, refused when it is anywhere else.
    fn on_canvas(&self, url: &str) -> Result<String, CanvasError> {
        if url.starts_with('/') && !url.starts_with("//") {
            return Ok(format!("{}{url}", self.address));
        }
        match split_address(url) {
            Some((origin, path)) if origin == self.address && !path.starts_with('\\') => {
                Ok(format!("{origin}{path}"))
            }
            found => {
                let there = found.map_or("another address".to_string(), |(origin, _)| origin);
                refused(format!(
                    "Canvas pointed GraderCraft to {there}, which is not {}. Nothing was sent \
                     there. If your school's Canvas lives at that address, enter it as the \
                     Canvas address.",
                    self.address
                ))
            }
        }
    }

    fn send(
        &self,
        method: &'static str,
        url: &str,
        body: CanvasBody,
    ) -> Result<CanvasReply, CanvasError> {
        let request = CanvasRequest {
            method,
            url: self.on_canvas(url)?,
            token: Some(self.token.clone()),
            body,
        };
        for attempt in 0.. {
            let reply = self.web.send(&request).map_err(|why| {
                let mut message = format!("Could not reach Canvas at {}: {why}", self.address);
                if method == "PUT" {
                    message.push_str(
                        ". Canvas may have saved this grade all the same: check it there \
                         before sending it again.",
                    );
                }
                CanvasError::Refused(message)
            })?;
            // Canvas says it is busy with a 429; older ones with a 403.
            let busy = reply.status == 429
                || (reply.status == 403 && reply.body.contains("Rate Limit Exceeded"));
            if !busy {
                return checked(reply);
            }
            if attempt + 1 == TRIES {
                break;
            }
            let wait = reply
                .retry_after
                .and_then(|seconds| seconds.trim().parse().ok())
                .map_or(Duration::from_secs(1 << attempt), Duration::from_secs);
            if !(self.pause)(wait.min(LONGEST_PAUSE)) {
                return refused("Stopped before this grade was sent.");
            }
        }
        refused("Canvas is busy (rate limit). Try again in a minute.")
    }

    fn list(&self, path: &str) -> Result<Vec<Value>, CanvasError> {
        let mut found = Vec::new();
        let mut next = Some(path.to_string());
        let mut pages = 0;
        while let Some(url) = next {
            pages += 1;
            if pages > MOST_PAGES {
                return refused("Canvas kept sending more pages; stopped after 200.");
            }
            let reply = self.send("GET", &url, CanvasBody::None)?;
            next = reply.link.as_deref().and_then(next_link);
            let Value::Array(items) = reply.json() else {
                return refused("Canvas sent an unexpected answer.");
            };
            found.extend(items);
        }
        Ok(found)
    }

    /// The name of the account the token belongs to.
    pub fn account(&self) -> Result<String, CanvasError> {
        let found = self
            .send("GET", "/api/v1/users/self", CanvasBody::None)?
            .json();
        match (&found["name"], found["id"].as_i64()) {
            (Value::String(name), _) if !name.is_empty() => Ok(name.clone()),
            (_, Some(id)) => Ok(id.to_string()),
            // A sign-in page, or something that is not Canvas.
            _ => refused(format!(
                "{} did not answer like Canvas. Check the address.",
                self.address
            )),
        }
    }

    /// The courses this account teaches, or helps teach.
    pub fn courses(&self) -> Result<Vec<CanvasCourse>, CanvasError> {
        Ok(self
            .list("/api/v1/courses?enrollment_state=active&per_page=100")?
            .iter()
            .filter(|item| item["access_restricted_by_date"] != true)
            .filter_map(|item| {
                Some(CanvasCourse {
                    id: item["id"].as_i64()?,
                    name: item["name"].as_str().unwrap_or_default().into(),
                    course_code: item["course_code"].as_str().unwrap_or_default().into(),
                })
            })
            .collect())
    }

    pub fn assignments(&self, course_id: i64) -> Result<Vec<CanvasAssignment>, CanvasError> {
        Ok(self
            .list(&format!(
                "/api/v1/courses/{course_id}/assignments?per_page=100"
            ))?
            .iter()
            .filter_map(|item| {
                Some(CanvasAssignment {
                    id: item["id"].as_i64()?,
                    name: item["name"].as_str().unwrap_or_default().into(),
                    points_possible: item["points_possible"].as_f64(),
                })
            })
            .collect())
    }

    /// Upload a PDF for a comment on a student's submission: its Canvas file
    /// number.
    pub fn upload(
        &self,
        place: Place<'_>,
        name: &str,
        content: Vec<u8>,
    ) -> Result<i64, CanvasError> {
        let ticket = self
            .send(
                "POST",
                &format!("{}/comments/files", place.path()),
                CanvasBody::Form(vec![
                    ("name".into(), name.into()),
                    ("size".into(), content.len().to_string()),
                    ("content_type".into(), "application/pdf".into()),
                ]),
            )?
            .json();
        let Some(store) = ticket["upload_url"].as_str() else {
            return refused("Canvas did not offer an upload address.");
        };
        // The file store is another host, and gets no token.
        if !split_address(store).is_some_and(|(origin, _)| private(&origin)) {
            return refused("Canvas offered an upload address that is not private.");
        }
        let fields = ticket["upload_params"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(name, value)| {
                let text = match value {
                    Value::String(text) => text.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                (name.clone(), text)
            })
            .collect();
        let uploaded = self
            .web
            .send(&CanvasRequest {
                method: "POST",
                url: store.to_string(),
                token: None,
                body: CanvasBody::File {
                    fields,
                    name: name.into(),
                    content,
                },
            })
            .map_err(|why| CanvasError::Refused(format!("Uploading {name} failed: {why}")))?;
        // Its answer may name where the upload is confirmed: on Canvas.
        let confirmed = match &uploaded.location {
            Some(place) if uploaded.status == 201 || (300..400).contains(&uploaded.status) => {
                self.send("GET", place, CanvasBody::None)?
            }
            _ => checked(uploaded)?,
        };
        match confirmed.json()["id"].as_i64() {
            Some(id) => Ok(id),
            None => refused(format!("Canvas did not confirm the upload of {name}.")),
        }
    }

    pub fn post_grade(
        &self,
        place: Place<'_>,
        grade: &str,
        comment: Option<&str>,
        file: Option<i64>,
    ) -> Result<(), CanvasError> {
        let mut form = vec![("submission[posted_grade]".to_string(), grade.to_string())];
        if let Some(comment) = comment {
            form.push(("comment[text_comment]".into(), comment.into()));
        }
        if let Some(file) = file {
            form.push(("comment[file_ids][]".into(), file.to_string()));
        }
        self.send("PUT", &place.path(), CanvasBody::Form(form))?;
        Ok(())
    }
}

/// A reply that did what was asked, or why not.
fn checked(reply: CanvasReply) -> Result<CanvasReply, CanvasError> {
    let status = reply.status;
    if (200..300).contains(&status) {
        return Ok(reply);
    }
    if (300..400).contains(&status) {
        let there = reply
            .location
            .as_deref()
            .and_then(split_address)
            .map(|(origin, _)| format!(" to {}", host_of(&origin)))
            .unwrap_or_default();
        return refused(format!(
            "Canvas sent GraderCraft elsewhere{there}, so nothing was saved. Enter the address \
             your browser shows once Canvas has opened as the Canvas address."
        ));
    }
    let message = match status {
        401 => {
            "Canvas did not accept the access token. Create a new one in Canvas \
             (Account → Settings → New Access Token)."
        }
        403 => "Canvas says this account may not do that here.",
        404 => "Canvas could not find that course, assignment or student.",
        _ => &format!("Canvas answered {status}."),
    };
    let body = reply.json();
    let detail: Vec<&str> = match &body["errors"] {
        Value::Array(errors) => errors
            .iter()
            .filter_map(|error| error["message"].as_str().or(error.as_str()))
            .collect(),
        _ => body["message"].as_str().into_iter().collect(),
    };
    let detail: String = detail.join("; ").chars().take(300).collect();
    refused(format!("{message} {detail}").trim())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Answers with the replies given, in order, and keeps what was asked.
    #[derive(Default)]
    pub(crate) struct Scripted {
        pub replies: Mutex<Vec<Result<CanvasReply, String>>>,
        pub asked: Mutex<Vec<CanvasRequest>>,
    }

    impl Scripted {
        pub(crate) fn new(replies: Vec<CanvasReply>) -> Self {
            Self {
                replies: Mutex::new(replies.into_iter().rev().map(Ok).collect()),
                asked: Mutex::default(),
            }
        }
    }

    impl CanvasWeb for Scripted {
        fn send(&self, request: &CanvasRequest) -> Result<CanvasReply, String> {
            self.asked.lock().unwrap().push(request.clone());
            self.replies.lock().unwrap().pop().expect("a reply")
        }
    }

    pub(crate) fn reply(status: u16, body: &str) -> CanvasReply {
        CanvasReply {
            status,
            body: body.into(),
            ..CanvasReply::default()
        }
    }

    const HOME: &str = "https://school.test";
    const PLACE: Place<'static> = Place {
        course_id: 7,
        assignment_id: 70,
        student_id: "00 1/2",
    };

    fn client(web: &Scripted) -> CanvasClient<'_> {
        CanvasClient::new(web, HOME, " secret ", &|_| true)
    }

    #[test]
    fn a_canvas_address_is_tidied_or_refused() {
        for (entered, kept) in [
            (
                "School.instructure.com/courses/1",
                "https://school.instructure.com",
            ),
            (" https://canvas.x.edu:443/ ", "https://canvas.x.edu"),
            ("https://canvas.x.edu:8443", "https://canvas.x.edu:8443"),
            ("http://localhost:3000/login", "http://localhost:3000"),
            ("http://[::1]:3000", "http://[::1]:3000"),
        ] {
            assert_eq!(canvas_address(entered).unwrap(), kept);
        }
        for entered in [
            "",
            "two words",
            "http://canvas.x.edu",
            "http://localhost.evil.test",
            "https://school.test@evil.test",
            "https://x.edu:port",
            "ftp://x.edu",
        ] {
            assert!(canvas_address(entered).is_err(), "{entered}");
        }
    }

    #[test]
    fn the_token_stays_on_canvas() {
        let web = Scripted::default();
        let client = client(&web);
        for url in [
            "https://evil.test/x",
            "http://school.test/x",
            "https://school.test.evil.test/x",
            "https://school.test@evil.test/x",
            "https://school.test:444/x",
            "https://school.test\\@evil.test/x",
            "//evil.test/x",
        ] {
            assert!(client.on_canvas(url).is_err(), "{url}");
        }
        for url in [
            "/x?y",
            "https://school.test/x?y",
            "https://SCHOOL.test:443/x?y",
        ] {
            assert_eq!(client.on_canvas(url).unwrap(), "https://school.test/x?y");
        }
    }

    #[test]
    fn lists_follow_their_next_pages_on_canvas_only() {
        let mut first = reply(
            200,
            r#"[{"id": 1, "name": "A", "course_code": "a"}, {"id": 2, "access_restricted_by_date": true}]"#,
        );
        first.link = Some(
            "<https://school.test/p1>; rel=\"current\", <https://school.test/p2>; rel=\"next\""
                .into(),
        );
        let web = Scripted::new(vec![first.clone(), reply(200, r#"[{"id": 3}]"#)]);
        let ids: Vec<i64> = client(&web)
            .courses()
            .unwrap()
            .iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(ids, [1, 3]);
        assert_eq!(web.asked.lock().unwrap()[1].url, "https://school.test/p2");

        first.link = Some("<https://evil.test/p2>; rel=\"next\"".into());
        let web = Scripted::new(vec![first]);
        assert!(client(&web).courses().is_err());
        assert_eq!(web.asked.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_grade_is_put_for_the_student() {
        let web = Scripted::new(vec![reply(200, "{}")]);
        client(&web)
            .post_grade(PLACE, "7.5", Some("Good & clear"), Some(9))
            .unwrap();
        let asked = &web.asked.lock().unwrap()[0];
        assert_eq!(
            (asked.method, asked.url.as_str(), asked.token.as_deref()),
            (
                "PUT",
                "https://school.test/api/v1/courses/7/assignments/70/submissions/sis_user_id:00%201%2F2",
                Some("secret")
            )
        );
        let (kind, bytes) = asked.body.written().unwrap();
        assert_eq!(kind, "application/x-www-form-urlencoded");
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            "submission%5Bposted_grade%5D=7.5&comment%5Btext_comment%5D=Good%20%26%20clear\
             &comment%5Bfile_ids%5D%5B%5D=9"
        );
    }

    #[test]
    fn a_busy_canvas_is_asked_again_until_stopped() {
        let mut busy = reply(429, "");
        busy.retry_after = Some("500".into());
        let old = reply(403, "403 Forbidden (Rate Limit Exceeded)");
        let waits = Mutex::new(Vec::new());
        let pause = |wait: Duration| {
            waits.lock().unwrap().push(wait.as_secs());
            true
        };
        let web = Scripted::new(vec![busy.clone(), old, reply(200, "{}")]);
        CanvasClient::new(&web, HOME, "t", &pause)
            .post_grade(PLACE, "1", None, None)
            .unwrap();
        assert_eq!(*waits.lock().unwrap(), [60, 2]);

        let web = Scripted::new(vec![busy.clone(); 4]);
        let error = client(&web).account().unwrap_err().to_string();
        assert!(error.contains("busy"), "{error}");
        let web = Scripted::new(vec![busy]);
        let stopped = CanvasClient::new(&web, HOME, "t", &|_| false).account();
        assert!(stopped.unwrap_err().to_string().contains("Stopped"));
    }

    #[test]
    fn refusals_are_explained_and_a_redirect_is_never_success() {
        let mut moved = reply(302, "");
        moved.location = Some("https://sso.test/login?x=1".into());
        for (answer, why) in [
            (moved, "elsewhere to sso.test, so nothing was saved"),
            (reply(401, ""), "did not accept the access token"),
            (
                reply(404, r#"{"errors": [{"message": "no such user"}]}"#),
                "student. no such user",
            ),
            (reply(500, "oops"), "Canvas answered 500."),
        ] {
            let web = Scripted::new(vec![answer]);
            let error = client(&web)
                .post_grade(PLACE, "1", None, None)
                .unwrap_err()
                .to_string();
            assert!(error.contains(why), "{error}");
            assert!(!error.contains("secret"));
        }
        // No reply to a grade: it may have arrived.
        let web = Scripted::default();
        web.replies.lock().unwrap().push(Err("timeout".into()));
        let error = client(&web).post_grade(PLACE, "1", None, None).unwrap_err();
        assert!(error.to_string().contains("may have saved"));
        // A page that is not Canvas's answer.
        let web = Scripted::new(vec![reply(200, "<html>")]);
        assert!(client(&web).account().is_err());
    }

    #[test]
    fn a_file_goes_to_the_store_without_the_token_and_is_confirmed_on_canvas() {
        let ticket =
            r#"{"upload_url": "https://store.test/up", "upload_params": {"key": "k", "n": 5}}"#;
        let mut stored = reply(201, "");
        stored.location = Some("https://school.test/api/v1/files/9".into());
        let web = Scripted::new(vec![
            reply(200, ticket),
            stored.clone(),
            reply(200, r#"{"id": 9}"#),
        ]);
        let id = client(&web).upload(PLACE, "feedback.pdf", b"%PDF".to_vec());
        assert_eq!(id.unwrap(), 9);
        let asked = web.asked.lock().unwrap();
        assert_eq!(
            (asked[1].url.as_str(), &asked[1].token),
            ("https://store.test/up", &None)
        );
        let (kind, bytes) = asked[1].body.written().unwrap();
        assert!(kind.starts_with("multipart/form-data; boundary="));
        let text = String::from_utf8(bytes).unwrap();
        // The file comes last, as file stores ask.
        assert!(
            text.find("name=\"key\"").unwrap() < text.find("filename=\"feedback.pdf\"").unwrap()
        );
        assert!(text.contains("name=\"n\"\r\n\r\n5\r\n"));
        assert_eq!(asked[2].token.as_deref(), Some("secret"));

        // A confirmation elsewhere is not followed with the token.
        stored.location = Some("https://store.test/confirm".into());
        let web = Scripted::new(vec![reply(200, ticket), stored]);
        assert!(client(&web).upload(PLACE, "f.pdf", vec![]).is_err());
        assert_eq!(web.asked.lock().unwrap().len(), 2);
        let open = r#"{"upload_url": "http://store.test/up"}"#;
        let web = Scripted::new(vec![reply(200, open)]);
        assert!(client(&web).upload(PLACE, "f.pdf", vec![]).is_err());
    }

    /// The real network code, against a server on this computer that answers
    /// `answer` once: what it was sent.
    fn over_the_wire(answer: &'static str, request: CanvasRequest) -> (CanvasReply, String) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut got = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let text = String::from_utf8_lossy(&got).to_lowercase();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let length = head
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length: "))
                        .map_or(0, |length| length.trim().parse().unwrap());
                    if body.len() >= length {
                        break;
                    }
                }
                let read = stream.read(&mut buffer).unwrap();
                assert!(read > 0, "the request ended early");
                got.extend_from_slice(&buffer[..read]);
            }
            stream.write_all(answer.as_bytes()).unwrap();
            String::from_utf8(got).unwrap()
        });
        let request = CanvasRequest {
            url: format!("http://{address}{}", request.url),
            ..request
        };
        let reply = SystemCanvasWeb::default().send(&request).unwrap();
        (reply, server.join().unwrap())
    }

    #[test]
    fn requests_are_written_as_canvas_reads_them() {
        let (reply, sent) = over_the_wire(
            "HTTP/1.1 302 Found\r\nLocation: /elsewhere\r\nContent-Length: 0\r\n\r\n",
            CanvasRequest {
                method: "PUT",
                url: "/api/v1/x:1%2F2".into(),
                token: Some("secret".into()),
                body: CanvasBody::Form(vec![("submission[posted_grade]".into(), "7.5".into())]),
            },
        );
        // Not followed: the server was asked once.
        assert_eq!(
            (reply.status, reply.location.as_deref()),
            (302, Some("/elsewhere"))
        );
        assert!(
            sent.starts_with("PUT /api/v1/x:1%2F2 HTTP/1.1\r\n"),
            "{sent}"
        );
        assert!(sent.contains("authorization: Bearer secret\r\n"), "{sent}");
        assert!(sent.ends_with("\r\n\r\nsubmission%5Bposted_grade%5D=7.5"));

        let (reply, sent) = over_the_wire(
            "HTTP/1.1 429 Busy\r\nRetry-After: 3\r\nLink: <x>; rel=\"next\"\r\nContent-Length: 2\r\n\r\n{}",
            CanvasRequest {
                method: "POST",
                url: "/up".into(),
                token: None,
                body: CanvasBody::File {
                    fields: vec![("key".into(), "k".into())],
                    name: "feedback.pdf".into(),
                    content: b"%PDF-1.7".to_vec(),
                },
            },
        );
        assert_eq!((reply.status, reply.body.as_str()), (429, "{}"));
        assert_eq!(reply.retry_after.as_deref(), Some("3"));
        assert!(reply.link.is_some());
        assert!(!sent.contains("authorization"));
        assert!(sent.contains("\r\n\r\n%PDF-1.7\r\n--gradercraft-"));
    }
}
