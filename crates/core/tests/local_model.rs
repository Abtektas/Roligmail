//! Translations and summaries by a made-up server.

use roligmail_core::CoreError;
use roligmail_core::ai::Provider;
use roligmail_core::llama::MODELS;
use roligmail_core::local_model::{LocalModel, Server};
use roligmail_core::summary::{Model, Request};
use roligmail_core::translate::{Availability, Cancel, Outcome, Stopped};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request as Asked, Respond, ResponseTemplate};

const SIZE: u64 = 3_000_000_000;

/// Runs `work` where the app does: on a thread for work that blocks.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(work).await.unwrap()
}

async fn ollama(models: Value) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "models": models })))
        .mount(&server)
        .await;
    server
}

async fn answers(server: &MockServer, answer: impl Respond + 'static) {
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(answer)
        .mount(server)
        .await;
}

fn model(server: &MockServer, name: &str) -> LocalModel {
    LocalModel::new(Server::new(&server.uri()).unwrap(), name)
}

fn says(content: &Value) -> ResponseTemplate {
    let message = json!({ "role": "assistant", "content": content.to_string() });
    ResponseTemplate::new(200)
        .set_body_json(json!({ "message": message, "done": true, "done_reason": "stop" }))
}

/// The bodies that were sent to the model.
async fn sent(server: &MockServer) -> Vec<Value> {
    let all = server.received_requests().await.unwrap();
    all.iter()
        .filter(|r| r.url.path() == "/api/chat")
        .map(|r| r.body_json().unwrap())
        .collect()
}

/// The texts a request asks to translate.
fn question(asked: &Asked) -> serde_json::Map<String, Value> {
    let body: Value = asked.body_json().unwrap();
    serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap()
}

/// Translates into capitals.
fn capitals(asked: &Asked) -> ResponseTemplate {
    let done: serde_json::Map<String, Value> = question(asked)
        .into_iter()
        .map(|(k, v)| (k, json!(v.as_str().unwrap().to_uppercase())))
        .collect();
    says(&Value::Object(done))
}

fn a_request() -> Request {
    Request {
        instructions: "Say what the mail is about.".into(),
        answer: "one sentence".into(),
        mail: "From: Ann\nSubject: Roof\n\nThe roof is old.".into(),
    }
}

#[tokio::test]
async fn models_of_the_cloud_are_left_out() {
    let server = ollama(json!([
        { "name": "small:4b", "size": SIZE, "capabilities": ["completion", "vision"] },
        { "name": "old:latest", "size": SIZE },
        { "name": "embed:latest", "size": SIZE, "capabilities": ["embedding"] },
        { "name": "far:latest", "size": SIZE, "remote_host": "https://ollama.com:443" },
        { "name": "alias:latest", "size": SIZE, "remote_model": "big:120b" },
        { "name": "big:120b-cloud", "size": SIZE },
        { "name": "big:cloud", "size": SIZE },
        { "name": "stub:latest", "size": 384 },
    ]))
    .await;
    answers(&server, capitals).await;
    let at = Server::new(&server.uri()).unwrap();
    let names = blocking(move || at.models()).await.unwrap();
    let names: Vec<_> = names.into_iter().map(|m| m.name).collect();
    assert_eq!(names, ["old:latest", "small:4b"]);

    // Nor does one get a text when it was chosen by hand.
    for name in [
        "far:latest",
        "alias:latest",
        "big:cloud",
        "stub:latest",
        "gone",
    ] {
        let model = model(&server, name);
        let (ready, summary) = blocking(move || {
            let ready = model.is_ready();
            (ready, model.summarize(&a_request(), &Cancel::new()))
        })
        .await;
        assert!(!ready, "{name}");
        assert!(matches!(summary, Err(CoreError::Summarize)), "{name}");
    }
    assert!(sent(&server).await.is_empty());
}

#[tokio::test]
async fn without_a_server_there_is_nothing_to_offer() {
    let server = ollama(json!([{ "name": "a", "size": SIZE }])).await;
    let provider = Provider::Local(model(&server, "a"));
    let look = |provider: Provider| {
        blocking(move || {
            let language = |to| provider.availability("nb", to).unwrap();
            let languages = (language("en"), language("xx"));
            (provider.model(), languages, provider.expects_model())
        })
    };
    assert!(!provider.expects_model(), "not asked yet");
    let there = (Availability::Installed, Availability::Unsupported);
    assert_eq!(look(provider.clone()).await, (Model::Ready, there, true));
    server.reset().await;
    let gone = (Availability::Unsupported, Availability::Unsupported);
    assert_eq!(look(provider).await, (Model::Unsupported, gone, false));

    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let nobody = format!("http://{}", free.local_addr().unwrap());
    drop(free);
    let nobody = Server::new(&nobody).unwrap();
    let asked = nobody.clone();
    assert_eq!(blocking(move || asked.models()).await, None);
    let provider = Provider::Local(LocalModel::new(nobody, "a"));
    assert_eq!(look(provider).await, (Model::Unsupported, gone, false));
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let elsewhere = ollama(json!([{ "name": "a", "size": SIZE }])).await;
    answers(&elsewhere, capitals).await;
    let server = ollama(json!([{ "name": "a", "size": SIZE }])).await;
    let to = format!("{}/api/chat", elsewhere.uri());
    answers(
        &server,
        ResponseTemplate::new(307).insert_header("location", to),
    )
    .await;
    let model = model(&server, "a");
    let done = blocking(move || model.summarize(&a_request(), &Cancel::new())).await;
    assert!(done.is_err());
    assert!(elsewhere.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn texts_come_back_in_their_order() {
    let server = ollama(json!([{ "name": "a", "size": SIZE }])).await;
    answers(&server, capitals).await;
    let mut texts: Vec<String> = (0..40)
        .map(|i| format!("text \"{i}\" <x1>b</x1>"))
        .collect();
    // More than one request can hold.
    texts.push("A sentence about the garden. ".repeat(400));
    let expected: Vec<String> = texts.iter().map(|t| t.to_uppercase()).collect();
    let model = model(&server, "a");
    let done = blocking(move || model.translate(&texts, "nb", "en-GB", &Cancel::new())).await;
    assert_eq!(done.unwrap(), Outcome::Done(expected));
    for body in sent(&server).await {
        assert_eq!(body["model"], "a");
        assert_eq!(body["stream"], false);
        assert!(body.get("tools").is_none());
        let system = body["messages"][0]["content"].as_str().unwrap();
        assert!(
            system.contains("from Norwegian Bokmål to English"),
            "{system}"
        );
        assert!(body["messages"][1]["content"].as_str().unwrap().len() < 5000);
    }
}

#[tokio::test]
async fn a_model_that_loses_count_is_asked_one_by_one() {
    let server = ollama(json!([{ "name": "a", "size": SIZE }])).await;
    answers(&server, |asked: &Asked| {
        if question(asked).len() > 1 {
            return says(&json!({ "t00": "only one" }));
        }
        capitals(asked)
    })
    .await;
    let model = model(&server, "a");
    let texts = ["en".to_owned(), "to".to_owned()];
    let done = blocking(move || model.translate(&texts, "nb", "en", &Cancel::new())).await;
    assert_eq!(done.unwrap(), Outcome::Done(vec!["EN".into(), "TO".into()]));
}

#[tokio::test]
async fn an_answer_of_no_use_is_an_error() {
    let cut = json!({ "message": { "content": "{\"t00\": \"a\"}" }, "done_reason": "length" });
    for answer in [
        ResponseTemplate::new(500),
        ResponseTemplate::new(200).set_body_string("no json"),
        ResponseTemplate::new(200).set_body_json(cut),
        says(&json!({ "t00": "" })),
        says(&json!({ "t00": "on and on ".repeat(100) })),
        says(&json!({ "t00": 5 })),
    ] {
        let server = ollama(json!([{ "name": "a", "size": SIZE }])).await;
        answers(&server, answer).await;
        let model = model(&server, "a");
        let done =
            blocking(move || model.translate(&["en".into()], "nb", "en", &Cancel::new())).await;
        assert!(matches!(done, Err(CoreError::Translate)));
    }
}

#[tokio::test]
async fn a_summary_is_a_field_of_the_answer() {
    let server = ollama(json!([{ "name": "a", "size": SIZE }])).await;
    let answer = json!({ "sender": "Ann", "summary": "Ann writes about the roof." });
    answers(&server, says(&answer)).await;
    let model = model(&server, "a");
    let done = blocking(move || model.summarize(&a_request(), &Cancel::new())).await;
    assert_eq!(
        done.unwrap(),
        Outcome::Done("Ann writes about the roof.".into())
    );
    let body = &sent(&server).await[0];
    assert_eq!(body["messages"][1]["content"], a_request().mail);
    assert_eq!(body["format"]["required"], json!(["sender", "summary"]));
}

#[tokio::test]
async fn closing_the_mail_ends_the_wait() {
    let server = ollama(json!([{ "name": "a", "size": SIZE }])).await;
    answers(&server, says(&json!({})).set_delay(Duration::from_secs(30))).await;
    let model = model(&server, "a");
    let cancel = Cancel::new();
    let stop = cancel.clone();
    let start = Instant::now();
    let work = tokio::spawn(blocking(move || {
        model.translate(&["en".into()], "nb", "en", &cancel)
    }));
    tokio::time::sleep(Duration::from_millis(500)).await;
    stop.cancel();
    let done = work.await.unwrap().unwrap();
    assert_eq!(done, Outcome::Stopped(Stopped::Cancelled));
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn a_model_is_pulled_with_its_progress() {
    let offered = MODELS[0];
    let server = ollama(json!([{ "name": offered.name, "size": SIZE }])).await;
    let pull = |server: &MockServer| {
        let at = Server::new(&server.uri()).unwrap();
        blocking(move || {
            let seen = std::sync::Mutex::new(Vec::new());
            let done = at.pull(&offered, &Cancel::new(), |n| seen.lock().unwrap().push(n));
            (done, seen.into_inner().unwrap())
        })
    };
    let report = |lines: &str| ResponseTemplate::new(200).set_body_string(lines);
    let good = r#"{"status":"pulling manifest"}
{"status":"pulling a","digest":"a","total":100}
{"status":"pulling a","digest":"a","total":100,"completed":60}
{"status":"pulling a","digest":"a","total":100,"completed":100}
{"status":"pulling b","digest":"b","total":10,"completed":10}
{"status":"success"}
"#;
    let failed = "{\"status\":\"pulling manifest\"}\n{\"error\":\"no space\"}\n";
    for (lines, works) in [(good, true), (failed, false), ("", false)] {
        let _here = Mock::given(method("POST"))
            .and(path("/api/pull"))
            .respond_with(report(lines))
            .mount_as_scoped(&server)
            .await;
        let (done, seen) = pull(&server).await;
        assert_eq!(done.is_ok(), works, "{lines}");
        if works {
            assert_eq!(seen, [0, 60, 100, 110]);
        }
    }
}

#[tokio::test]
async fn a_model_whose_server_does_not_run_is_not_ready() {
    let model = LocalModel::new(None, "a");
    let ready = blocking(move || {
        let answer = model.summarize(&a_request(), &Cancel::new());
        (model.is_ready(), answer.is_err())
    });
    assert_eq!(ready.await, (false, true));
}

/// Speaks as llama.cpp does, and returns what it was asked.
#[tokio::test]
async fn llama_cpp_is_asked_through_its_socket() {
    use std::io::{BufRead, BufReader, Read, Write};
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("s.sock");
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let (asked, bodies) = std::sync::mpsc::channel::<Value>();
    std::thread::spawn(move || {
        for (i, stream) in listener.incoming().enumerate() {
            let mut stream = BufReader::new(stream.unwrap());
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                stream.read_line(&mut line).unwrap();
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                if line.trim().is_empty() {
                    break;
                }
                head += &line;
            }
            let mut body = vec![0; length];
            stream.read_exact(&mut body).unwrap();
            let (status, answer) = if head.starts_with("GET /v1/models ") {
                // It loads the model at first.
                let loading = json!({ "error": { "message": "Loading model", "code": 503 } });
                let loaded = json!({ "data": [{ "id": "a" }] });
                if i == 0 {
                    (503, loading)
                } else {
                    (200, loaded)
                }
            } else {
                assert!(head.starts_with("POST /v1/chat/completions "), "{head}");
                asked.send(serde_json::from_slice(&body).unwrap()).unwrap();
                let content = json!({ "sender": "Ann", "summary": "The roof." }).to_string();
                let message = json!({ "role": "assistant", "content": content });
                let reason = if i < 5 { "stop" } else { "length" };
                (
                    200,
                    json!({ "choices": [{ "message": message, "finish_reason": reason }] }),
                )
            };
            let answer = answer.to_string();
            let head = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\n\
                 content-length: {}\r\nconnection: close\r\n\r\n",
                answer.len()
            );
            let stream = stream.get_mut();
            stream.write_all((head + &answer).as_bytes()).unwrap();
        }
    });
    blocking(move || {
        let server = Server::llama(&socket);
        assert!(!server.answers());
        assert!(server.answers());
        assert!(!LocalModel::new(server.clone(), "b").is_ready());
        let model = LocalModel::new(server, "a");
        let summary = || model.summarize(&a_request(), &Cancel::new());
        assert_eq!(summary().unwrap(), Outcome::Done("The roof.".into()));
        // Cut off.
        assert!(summary().is_err());
    })
    .await;
    let body = bodies.recv().unwrap();
    assert_eq!(body["messages"][1]["content"], a_request().mail);
    let schema = &body["response_format"]["json_schema"]["schema"];
    assert_eq!(schema["required"], json!(["sender", "summary"]));
}
