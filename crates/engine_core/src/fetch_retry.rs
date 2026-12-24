//! How a page fetches one of its files over a connection that stalls or drops.
//!
//! The policy only: the browser is behind [`Connection`], so every rule here is tested natively.
//! `web` holds the browser's side.

use std::future::Future;
use std::time::Duration;

/// How long a server has to answer with its headers.
const HEADERS_DEADLINE: Duration = Duration::from_secs(30);
/// The slowest connection a file's body is waited for, in bytes a second: 1 Mbit/s.
const SLOWEST_BYTES_PER_SECOND: u64 = 1_000_000 / 8;
/// The least time any body is given, however small.
const SHORTEST_BODY_DEADLINE: Duration = Duration::from_secs(30);
/// The time a body is given when the server does not say how long it is.
const UNKNOWN_LENGTH_BODY_DEADLINE: Duration = Duration::from_secs(120);
/// The pauses before the second and third attempts.
const BACKOFF: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];
/// The longest pause a server may ask for. Past it the fetch fails: a page that sits on its
/// loading line for minutes is a page that has failed without saying so.
const LONGEST_RETRY_AFTER: Duration = Duration::from_secs(60);

/// What a server's headers said.
pub(crate) struct Answer<Body> {
    pub(crate) status: u16,
    pub(crate) content_length: Option<u64>,
    /// The `Retry-After` header, where it is a number of seconds.
    pub(crate) retry_after_seconds: Option<u64>,
    pub(crate) body: Body,
}

/// One browser, or a test's stand-in for it.
pub(crate) trait Connection {
    type Body;
    /// Ask for `url`, answering once the headers are here. Each call is an attempt of its own.
    fn request(&self, url: &str) -> impl Future<Output = Result<Answer<Self::Body>, String>>;
    /// The whole body of an answer.
    fn read(&self, body: Self::Body) -> impl Future<Output = Result<Vec<u8>, String>>;
    fn sleep(&self, duration: Duration) -> impl Future<Output = ()>;
    /// End the latest attempt, so a stalled download does not keep running behind its successor.
    fn abort(&self);
}

/// Why a file did not arrive.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FetchFailure {
    #[error("HTTP {0}")]
    Status(u16),
    #[error("no answer in {} s", .0.as_secs())]
    HeadersTimedOut(Duration),
    #[error("the download stalled: not finished in {} s", .0.as_secs())]
    BodyTimedOut(Duration),
    #[error("{0}")]
    Dropped(String),
}

impl FetchFailure {
    /// Whether another attempt could go better. A file that is not there will not be there next
    /// time; a busy server, a failing one and a bad connection may recover.
    fn is_worth_retrying(&self) -> bool {
        match self {
            Self::Status(status) => matches!(status, 408 | 429 | 500..=599),
            Self::HeadersTimedOut(_) | Self::BodyTimedOut(_) | Self::Dropped(_) => true,
        }
    }
}

/// Fetch `url`, trying three times in all.
pub(crate) async fn fetch_with_retries(
    connection: &impl Connection,
    url: &str,
) -> Result<Vec<u8>, FetchFailure> {
    let mut pauses = BACKOFF.into_iter();
    loop {
        let (failure, retry_after_seconds) = match attempt(connection, url).await {
            Ok(bytes) => return Ok(bytes),
            Err(failed) => failed,
        };
        let Some(pause) = pauses.next().filter(|_| failure.is_worth_retrying()) else {
            return Err(failure);
        };
        let pause = retry_after_seconds.map_or(pause, Duration::from_secs);
        if pause > LONGEST_RETRY_AFTER {
            return Err(failure);
        }
        log::warn!("fetch {url}: {failure}; trying again in {} s", pause.as_secs());
        connection.sleep(pause).await;
    }
}

/// One attempt, and the pause its server asked for if it failed.
async fn attempt(
    connection: &impl Connection,
    url: &str,
) -> Result<Vec<u8>, (FetchFailure, Option<u64>)> {
    let answer = match before(connection, HEADERS_DEADLINE, connection.request(url)).await {
        Some(answer) => answer.map_err(|error| (FetchFailure::Dropped(error), None))?,
        None => return Err((FetchFailure::HeadersTimedOut(HEADERS_DEADLINE), None)),
    };
    if !(200..300).contains(&answer.status) {
        connection.abort();
        return Err((FetchFailure::Status(answer.status), answer.retry_after_seconds));
    }
    let deadline = body_deadline(answer.content_length);
    match before(connection, deadline, connection.read(answer.body)).await {
        Some(bytes) => bytes.map_err(|error| (FetchFailure::Dropped(error), None)),
        None => Err((FetchFailure::BodyTimedOut(deadline), None)),
    }
}

fn body_deadline(content_length: Option<u64>) -> Duration {
    content_length.map_or(UNKNOWN_LENGTH_BODY_DEADLINE, |bytes| {
        Duration::from_secs(bytes.div_ceil(SLOWEST_BYTES_PER_SECOND)).max(SHORTEST_BODY_DEADLINE)
    })
}

/// `work`'s answer, or `None` with the attempt aborted once `deadline` has passed.
async fn before<Output>(
    connection: &impl Connection,
    deadline: Duration,
    work: impl Future<Output = Output>,
) -> Option<Output> {
    use std::task::Poll;
    let mut work = std::pin::pin!(work);
    let mut timer = std::pin::pin!(connection.sleep(deadline));
    let answer = std::future::poll_fn(|context| {
        // The work first, so an answer that arrives with the deadline counts.
        if let Poll::Ready(answer) = work.as_mut().poll(context) {
            return Poll::Ready(Some(answer));
        }
        timer.as_mut().poll(context).map(|()| None)
    })
    .await;
    if answer.is_none() {
        connection.abort();
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    /// What the stand-in server does with one attempt.
    enum Script {
        Serve(&'static [u8]),
        Status(u16, Option<u64>),
        Refuse,
        StallHeaders,
        /// Headers with this `Content-Length`, then nothing.
        StallBody(Option<u64>),
        DropBody,
    }

    #[derive(Default)]
    struct FakeConnection {
        scripts: RefCell<VecDeque<Script>>,
        /// Every pause and deadline that ran out, in order. A stalled future never finishes, so
        /// only those are ever slept through.
        slept: RefCell<Vec<u64>>,
        aborted: RefCell<usize>,
        requests: RefCell<usize>,
    }

    impl Connection for FakeConnection {
        type Body = Script;

        async fn request(&self, _url: &str) -> Result<Answer<Script>, String> {
            *self.requests.borrow_mut() += 1;
            let script = self.scripts.borrow_mut().pop_front().expect("one attempt too many");
            let (status, content_length, retry_after_seconds) = match &script {
                Script::Refuse => return Err("refused".to_string()),
                Script::StallHeaders => std::future::pending().await,
                Script::Status(status, retry_after) => (*status, None, *retry_after),
                Script::StallBody(length) => (200, *length, None),
                Script::Serve(bytes) => (200, Some(bytes.len() as u64), None),
                Script::DropBody => (200, None, None),
            };
            Ok(Answer { status, content_length, retry_after_seconds, body: script })
        }

        async fn read(&self, body: Script) -> Result<Vec<u8>, String> {
            match body {
                Script::Serve(bytes) => Ok(bytes.to_vec()),
                Script::DropBody => Err("dropped".to_string()),
                _ => std::future::pending().await,
            }
        }

        async fn sleep(&self, duration: Duration) {
            self.slept.borrow_mut().push(duration.as_secs());
        }

        fn abort(&self) {
            *self.aborted.borrow_mut() += 1;
        }
    }

    fn fetch(scripts: impl IntoIterator<Item = Script>) -> (Result<Vec<u8>, FetchFailure>, FakeConnection) {
        let connection = FakeConnection {
            scripts: RefCell::new(scripts.into_iter().collect()),
            ..Default::default()
        };
        let outcome = pollster::block_on(fetch_with_retries(&connection, "/a.png"));
        (outcome, connection)
    }

    #[test]
    fn test_a_file_that_arrives_is_asked_for_once() {
        let (outcome, connection) = fetch([Script::Serve(b"art")]);
        assert_eq!(outcome, Ok(b"art".to_vec()));
        assert_eq!(connection.requests.take(), 1);
        assert_eq!(connection.slept.take(), Vec::<u64>::new());
    }

    #[test]
    fn test_a_refusal_a_drop_and_then_the_file_is_the_file() {
        let (outcome, connection) = fetch([Script::Refuse, Script::DropBody, Script::Serve(b"art")]);
        assert_eq!(outcome, Ok(b"art".to_vec()));
        assert_eq!(connection.slept.take(), [1, 3]);
    }

    #[test]
    fn test_three_attempts_are_all_there_are() {
        let (outcome, connection) = fetch([Script::Refuse, Script::Refuse, Script::Refuse]);
        assert_eq!(outcome, Err(FetchFailure::Dropped("refused".to_string())));
        assert_eq!(connection.requests.take(), 3);
    }

    #[test]
    fn test_a_missing_file_fails_at_once() {
        for status in [403, 404, 410] {
            let (outcome, connection) = fetch([Script::Status(status, None)]);
            assert_eq!(outcome, Err(FetchFailure::Status(status)));
            assert_eq!(connection.requests.take(), 1, "HTTP {status}");
        }
    }

    #[test]
    fn test_a_busy_or_failing_server_is_asked_again() {
        for status in [408, 429, 500, 503] {
            let (outcome, _) = fetch([Script::Status(status, None), Script::Serve(b"art")]);
            assert_eq!(outcome, Ok(b"art".to_vec()), "HTTP {status}");
        }
    }

    #[test]
    fn test_a_server_that_names_its_pause_is_given_it_up_to_a_minute() {
        let (outcome, connection) = fetch([Script::Status(429, Some(20)), Script::Serve(b"art")]);
        assert_eq!(outcome, Ok(b"art".to_vec()));
        assert_eq!(connection.slept.take(), [20]);

        let (outcome, connection) = fetch([Script::Status(429, Some(3600))]);
        assert_eq!(outcome, Err(FetchFailure::Status(429)));
        assert_eq!(connection.slept.take(), Vec::<u64>::new());
    }

    #[test]
    fn test_headers_that_never_come_are_given_thirty_seconds_and_aborted() {
        let (outcome, connection) = fetch([Script::StallHeaders, Script::Serve(b"art")]);
        assert_eq!(outcome, Ok(b"art".to_vec()));
        assert_eq!(connection.slept.take(), [30, 1]);
        assert_eq!(connection.aborted.take(), 1);
    }

    #[test]
    fn test_a_stalled_body_is_given_its_length_at_one_megabit_a_second() {
        for (length, deadline) in [(Some(10), 30), (Some(8_000_000), 64), (None, 120)] {
            let (outcome, connection) = fetch([Script::StallBody(length), Script::Serve(b"art")]);
            assert_eq!(outcome, Ok(b"art".to_vec()));
            assert_eq!(connection.slept.take(), [deadline, 1], "{length:?}");
            assert_eq!(connection.aborted.take(), 1);
        }
    }
}
