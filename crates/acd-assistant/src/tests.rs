use super::*;
use crate::transport::{run_turn, sse_reply, Mock};
use serde_json::json;

fn snap(toml: &str) -> Snapshot {
    Snapshot {
        tab: "Diagram".into(),
        project_name: "Demo".into(),
        units: "SI".into(),
        project_toml: toml.into(),
        solution: "feasible".into(),
        status: String::new(),
    }
}

#[test]
fn streams_text_and_reassembles_tool_input() {
    let m = Mock::default();
    m.push_sse(sse_reply(
        "Let me check.",
        &[("toolu_1", "get_solution", json!({}))],
        1200,
        40,
    ));
    let mut s = Session::new(RequestOptions::default(), Limits::default());
    s.begin_user_message(&snap("a = 1"), "why infeasible?");
    let mut shown = String::new();
    let mut tools = vec![];
    let turn = run_turn(
        &m,
        "sk-test",
        &s.request(),
        &mut |l| match l {
            Live::Text(t) => shown.push_str(&t),
            Live::ToolStart(n) => tools.push(n),
            _ => {}
        },
        &|| false,
    )
    .unwrap();
    assert_eq!(shown, "Let me check.");
    assert_eq!(tools, ["get_solution"]);
    assert_eq!(turn.stop_reason, "tool_use");
    let calls = s.accept_turn(&turn, 0);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].input.as_ref().unwrap(), &json!({}));
    assert!(s.spend.session_usd > 0.0);
    // Tool results close the loop; the request now carries assistant + results.
    s.push_tool_results(&[("toolu_1".into(), "ok".into(), false)]);
    let body = s.request();
    let msgs = body["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 3);
    assert_eq!(msgs[1]["role"], "assistant");
    assert_eq!(msgs[2]["content"][0]["tool_use_id"], "toolu_1");
}

#[test]
fn request_shape_and_caching() {
    let s = Session::new(RequestOptions::default(), Limits::default());
    let b = s.request();
    assert_eq!(b["stream"], true);
    assert_eq!(b["model"], "claude-sonnet-5-5");
    assert_eq!(b["cache_control"]["type"], "ephemeral");
    assert_eq!(b["thinking"]["type"], "adaptive");
    assert_eq!(b["output_config"]["effort"], "medium");
    assert!(b["tools"].as_array().unwrap().len() >= 10);
    // No deprecated knobs.
    assert!(b.get("temperature").is_none() && b["thinking"].get("budget_tokens").is_none());
}

#[test]
fn project_text_is_sent_once_until_it_changes() {
    let mut s = Session::new(RequestOptions::default(), Limits::default());
    s.begin_user_message(&snap("a = 1"), "q1");
    s.begin_user_message(&snap("a = 1"), "q2");
    s.begin_user_message(&snap("a = 2"), "q3");
    let b = s.request();
    let t = |i: usize| {
        b["messages"][i]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert!(t(0).contains("a = 1"));
    assert!(t(1).contains("unchanged"));
    assert!(t(2).contains("a = 2"));
}

#[test]
fn errors_and_limits() {
    let m = Mock::default();
    m.push_err(wire::error_from_status(
        401,
        r#"{"error":{"message":"bad key"}}"#,
    ));
    let s = Session::new(RequestOptions::default(), Limits::default());
    assert_eq!(
        run_turn(&m, "k", &s.request(), &mut |_| {}, &|| false).unwrap_err(),
        ApiError::Unauthorized
    );
    assert_eq!(
        run_turn(&m, "  ", &s.request(), &mut |_| {}, &|| false).unwrap_err(),
        ApiError::NoKey
    );
    assert!(matches!(
        wire::error_from_status(429, "{}"),
        ApiError::RateLimited(_)
    ));

    let mut s = Session::new(
        RequestOptions::default(),
        Limits {
            session_usd: 0.0001,
            month_usd: 0.0,
            max_rounds: 2,
        },
    );
    s.begin_user_message(&snap("x"), "hi");
    let m = Mock::default();
    m.push_sse(sse_reply("hello", &[], 100_000, 1000));
    let turn = run_turn(&m, "k", &s.request(), &mut |_| {}, &|| false).unwrap();
    s.accept_turn(&turn, 0);
    assert!(s.may_call(0).unwrap_err().contains("Session spend limit"));
    let mut s = Session::new(
        RequestOptions::default(),
        Limits {
            session_usd: 0.0,
            month_usd: 0.0,
            max_rounds: 1,
        },
    );
    s.begin_user_message(&snap("x"), "hi");
    let t = Turn::default();
    s.accept_turn(&t, 0);
    assert!(s.may_call(0).unwrap_err().contains("model calls"));
}

#[test]
fn truncated_stream_and_bad_tool_json() {
    let m = Mock::default();
    let full = sse_reply("hi", &[], 1, 1);
    m.push_sse(full[..full.len() - 40].to_string());
    let s = Session::new(RequestOptions::default(), Limits::default());
    assert!(matches!(
        run_turn(&m, "k", &s.request(), &mut |_| {}, &|| false),
        Err(ApiError::Protocol(_))
    ));

    // Tool input cut mid-JSON is reported per call, not as a crash.
    let mut acc = wire::Accumulator::default();
    for e in [
        json!({"type":"message_start","message":{"usage":{"input_tokens":1}}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"t","name":"set_parameter","input":{}}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\"aero.c"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"max_tokens"},"usage":{"output_tokens":5}}),
        json!({"type":"message_stop"}),
    ] {
        acc.event(&e.to_string()).unwrap();
    }
    let turn = acc.finish().unwrap();
    assert_eq!(turn.stop_reason, "max_tokens");
    assert!(turn.tool_calls()[0].2.is_err());
    // The private marker never goes back to the API.
    assert!(wire::assistant_message(&turn)["content"][0]
        .get("_input_error")
        .is_none());
}

#[test]
fn abandon_and_rollback_keep_history_valid() {
    let mut s = Session::new(RequestOptions::default(), Limits::default());
    s.begin_user_message(&snap("x"), "do it");
    let m = Mock::default();
    m.push_sse(sse_reply("", &[("t1", "run_optimizer", json!({}))], 10, 10));
    let turn = run_turn(&m, "k", &s.request(), &mut |_| {}, &|| false).unwrap();
    s.accept_turn(&turn, 0);
    s.abandon_pending();
    let b = s.request();
    let last = b["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["content"][0]["is_error"], true);
    s.rollback_last_user_message();
    assert_eq!(s.message_count(), 0);
}

#[test]
fn cancel_stops_the_stream() {
    let m = Mock::default();
    m.push_sse(sse_reply("hello there", &[], 1, 1));
    let s = Session::new(RequestOptions::default(), Limits::default());
    let r = run_turn(&m, "k", &s.request(), &mut |_| {}, &|| true);
    assert_eq!(r.unwrap_err(), ApiError::Cancelled);
}

#[cfg(feature = "http")]
mod http {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn serve(status: &str, body: String) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let status = status.to_string();
        std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            // Read the whole request (headers, then Content-Length bytes of
            // body). A single read can return only part of it, and closing
            // with unread bytes makes the OS reset the connection, which the
            // client then sees as a transport error instead of the reply.
            let mut buf: Vec<u8> = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                let n = c.read(&mut chunk).unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf).to_lowercase();
                if let Some(h) = text.find("\r\n\r\n") {
                    let len = text[..h]
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:"))
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if buf.len() >= h + 4 + len {
                        break;
                    }
                }
            }
            let req = String::from_utf8_lossy(&buf).to_lowercase();
            // The key and version go in headers, never in the URL or body.
            assert!(req.contains("x-api-key: sk-ant-test"));
            assert!(req.contains("anthropic-version: 2023-06-01"));
            assert!(req.starts_with("post /v1/messages"));
            let ct = if status.starts_with("200") {
                "text/event-stream"
            } else {
                "application/json"
            };
            let resp = format!("HTTP/1.1 {status}\r\ncontent-type: {ct}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            c.write_all(resp.as_bytes()).unwrap();
        });
        format!("http://{addr}")
    }

    #[test]
    fn real_http_stream_and_error_mapping() {
        let base = serve(
            "200 OK",
            sse_reply("héllo wörld", &[("t1", "get_solution", json!({}))], 10, 5),
        );
        let t = transport::Ureq::new(&base);
        let s = Session::new(RequestOptions::default(), Limits::default());
        let mut text = String::new();
        let turn = run_turn(
            &t,
            "sk-ant-test",
            &s.request(),
            &mut |l| {
                if let Live::Text(x) = l {
                    text.push_str(&x)
                }
            },
            &|| false,
        )
        .unwrap();
        assert_eq!(text, "héllo wörld");
        assert_eq!(turn.tool_calls().len(), 1);

        let base = serve(
            "401 Unauthorized",
            r#"{"error":{"type":"authentication_error","message":"invalid x-api-key"}}"#.into(),
        );
        let t = transport::Ureq::new(&base);
        let e = run_turn(&t, "sk-ant-test", &s.request(), &mut |_| {}, &|| false).unwrap_err();
        assert_eq!(e, ApiError::Unauthorized);

        let base = serve(
            "429 Too Many Requests",
            r#"{"error":{"message":"slow down"}}"#.into(),
        );
        let t = transport::Ureq::new(&base);
        let e = run_turn(&t, "sk-ant-test", &s.request(), &mut |_| {}, &|| false).unwrap_err();
        assert!(matches!(e, ApiError::RateLimited(m) if m == "slow down"));
    }
}
