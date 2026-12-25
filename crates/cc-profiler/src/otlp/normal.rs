//! What the telemetry of Claude Code says, in our words.
//!
//! Every span and every number is kept as it came, without what is private. Besides, what Claude Code tells in its events
//! becomes one of our bodies, and so does what only its spans know: when a request and a tool began. Nothing is said
//! twice in our words, so whoever reads may believe that a request that ended is one request.

use super::allow::as_json;
use super::decode::Request;
use crate::moment::{Anchor, before, duration};
use crate::words::{Names, mcp_server, name};
use lab_core::Stamp;
use lab_core::event::{Body, Event, Metric, RequestFailed, RequestFinished, Source, Span, Usage};
use lab_core::private::{Sealed, hex};
use opentelemetry_proto::tonic::logs::v1::LogRecord;
use opentelemetry_proto::tonic::metrics::v1::metric::Data;
use opentelemetry_proto::tonic::metrics::v1::{AggregationTemporality, NumberDataPoint, number_data_point};
use opentelemetry_proto::tonic::trace::v1 as trace;
use serde_json::Value;
use std::collections::BTreeMap;

/// The attributes of something. Claude Code writes the same number as a number in one place and as a text in another.
struct Attributes(BTreeMap<String, Value>);

impl Attributes {
    fn text(&self, key: &str) -> Option<String> {
        self.0.get(key).and_then(name)
    }

    fn number(&self, key: &str) -> Option<f64> {
        match self.0.get(key)? {
            Value::Number(number) => number.as_f64(),
            Value::String(text) => text.trim().parse().ok(),
            _ => None,
        }
        .filter(|number| number.is_finite())
    }

    fn count(&self, key: &str) -> Option<u64> {
        self.number(key).filter(|number| *number >= 0.0).map(|number| number as u64)
    }

    fn flag(&self, key: &str) -> Option<bool> {
        match self.0.get(key)? {
            Value::Bool(yes) => Some(*yes),
            Value::String(text) => text.parse().ok(),
            _ => None,
        }
    }

    fn small<T: TryFrom<u64>>(&self, key: &str) -> Option<T> {
        self.count(key).and_then(|number| T::try_from(number).ok())
    }

    fn names(&self) -> Names {
        Names {
            session: self.text("session.id"),
            agent: self.text("agent_id"),
            parent: self.text("parent_agent_id"),
            request: self.text("request_id"),
            tool: self.text("tool_use_id").or_else(|| self.text("gen_ai.tool.call.id")),
        }
    }

    fn tool(&self) -> String {
        self.text("tool_name").unwrap_or_else(|| "?".to_owned())
    }

    fn usage(&self) -> Usage {
        Usage {
            input: self.count("input_tokens").unwrap_or(0),
            output: self.count("output_tokens").unwrap_or(0),
            cache_read: self.count("cache_read_tokens").unwrap_or(0),
            cache_write: self.count("cache_creation_tokens").unwrap_or(0),
        }
    }
}

/// What this request says, that has reached us at this moment. It has to be [clean](super::allow::clean) already.
pub fn events(request: &Request, heard: Stamp) -> Vec<Event> {
    let anchor = Anchor(heard);
    let mut out = Vec::new();
    match request {
        Request::Traces(all) => {
            let spans = all.resource_spans.iter().flat_map(|group| &group.scope_spans).flat_map(|scope| &scope.spans);
            spans.for_each(|span| of_span(span, anchor, &mut out));
        }
        Request::Logs(all) => {
            let logs =
                all.resource_logs.iter().flat_map(|group| &group.scope_logs).flat_map(|scope| &scope.log_records);
            logs.for_each(|log| of_log(log, anchor, &mut out));
        }
        Request::Metrics(all) => {
            let metrics = all.resource_metrics.iter().flat_map(|group| &group.scope_metrics);
            for metric in metrics.flat_map(|scope| &scope.metrics) {
                of_metric(metric, anchor, &mut out);
            }
        }
    }
    out
}

fn of_span(span: &trace::Span, anchor: Anchor, out: &mut Vec<Event>) {
    let started = anchor.at_nanos(span.start_time_unix_nano).unwrap_or(anchor.0);
    let attributes = Attributes(as_json(&span.attributes));
    let names = attributes.names();
    match span.name.as_str() {
        "claude_code.llm_request" => {
            let model = attributes.text("model");
            out.push(names.event(started, Source::Otel, Body::RequestStarted { model }));
            if let Some(ttft) = attributes.number("ttft_ms") {
                // It counts from the last try, and there is an event for each one.
                let tries = span.events.iter().filter(|event| event.name == "gen_ai.request.attempt");
                let last = tries.filter_map(|event| anchor.at_nanos(event.time_unix_nano)).max_by_key(|at| at.mono_ns);
                let first = last.unwrap_or(started).plus(duration(ttft));
                out.push(names.event(first, Source::Otel, Body::RequestFirstEvent));
            }
        }
        "claude_code.tool" => {
            let tool = attributes.tool();
            let mcp_server = mcp_server(&tool);
            out.push(names.event(started, Source::Otel, Body::ToolStarted { tool, mcp_server, input: None }));
        }
        "claude_code.tool.blocked_on_user" => {
            let tool = attributes.tool();
            out.push(names.event(started, Source::Otel, Body::PermissionAsked { tool }));
        }
        _ => {}
    }
    let parent = Some(hex(&span.parent_span_id)).filter(|id| !id.is_empty());
    let kept = Span {
        name: span.name.clone(),
        trace_id: hex(&span.trace_id),
        span_id: hex(&span.span_id),
        parent_span_id: parent,
        duration_ns: span.end_time_unix_nano.saturating_sub(span.start_time_unix_nano),
        failed: span.status.as_ref().is_some_and(|status| status.code == trace::status::StatusCode::Error as i32),
        attributes: without_names(attributes),
    };
    out.push(names.event(started, Source::Otel, Body::Span(kept)));
}

/// What the event says already in its own fields does not go again in the attributes.
fn without_names(attributes: Attributes) -> BTreeMap<String, Value> {
    let mut all = attributes.0;
    for name in ["session.id", "gen_ai.conversation.id", "agent_id", "parent_agent_id", "request_id"] {
        all.remove(name);
    }
    if all.contains_key("tool_use_id") {
        all.remove("gen_ai.tool.call.id");
        all.remove("tool_use_id");
    }
    all
}

fn of_log(log: &LogRecord, anchor: Anchor, out: &mut Vec<Event>) {
    let said = anchor.at_nanos(log.time_unix_nano).or_else(|| anchor.at_nanos(log.observed_time_unix_nano));
    let at = said.unwrap_or(anchor.0);
    let attributes = Attributes(as_json(&log.attributes));
    let names = attributes.names();
    let mut say = |at: Stamp, body: Body| out.push(names.event(at, Source::Otel, body));
    let event = attributes.text("event.name").unwrap_or_default();
    let duration_ms = attributes.number("duration_ms");
    match event.strip_prefix("claude_code.").unwrap_or(&event) {
        // A try that got nowhere has the same event, and is no answer. If it was cut there may be another one, and when
        // there is not, `api_error` says so. If somebody cancelled it, nobody tries again.
        "api_request" if attributes.text("request_status").is_some() => {
            let error = attributes.text("request_status");
            let last = error.as_deref() == Some("cancelled");
            let model = attributes.text("model");
            let body = Body::RequestFailed(RequestFailed { model, error, last, ..Default::default() });
            // The provider gives each try a name of its own, and the request keeps the one of its last try. With this one
            // it would look like another request.
            let names = Names { request: names.request.clone().filter(|_| last), ..names };
            out.push(names.event(at, Source::Otel, body));
        }
        "api_request" => say(
            at,
            Body::RequestFinished(RequestFinished {
                model: attributes.text("model"),
                usage: attributes.usage(),
                stop_reason: attributes.text("stop_reason"),
                duration_ms,
                ttft_ms: attributes.number("ttft_ms"),
                speed: attributes.text("speed"),
                effort: attributes.text("effort"),
                attempts: attributes.small("attempt"),
                cost_usd: attributes.number("cost_usd"),
                query_source: attributes.text("query_source"),
            }),
        ),
        "api_error" => say(
            at,
            Body::RequestFailed(RequestFailed {
                model: attributes.text("model"),
                status: attributes.small("status_code"),
                error: attributes.text("error_type").or_else(|| attributes.text("error_class")),
                attempt: attributes.small("attempt"),
                retry_in_ms: None,
                last: true,
            }),
        ),
        "tool_result" => {
            let output = attributes.count("tool_result_size_bytes").map(Sealed::size_only);
            let ok = attributes.flag("success");
            say(at, Body::ToolFinished { tool: attributes.tool(), ok, duration_ms, output, exit_code: None });
        }
        "tool_decision" => {
            let allowed = attributes.text("decision").as_deref() == Some("accept");
            // It calls `config` whatever nobody was asked about, and says apart if the classifier of `auto` looked at it.
            let looked = attributes.text("classifier_verdict").is_some();
            let by =
                attributes.text("source").map(|by| if looked && by == "config" { "classifier".into() } else { by });
            say(at, Body::PermissionAnswered { tool: attributes.tool(), allowed, by, waited_ms: None });
        }
        "subagent_completed" => say(
            at,
            Body::AgentFinished {
                agent_type: attributes.text("agent_type"),
                ok: None,
                duration_ms,
                tool_uses: attributes.count("total_tool_uses"),
                tokens: attributes.count("total_tokens"),
            },
        ),
        "hook_execution_start" => {
            let Some(hook_event) = attributes.text("hook_event") else { return };
            say(at, Body::HookStarted { hook_event, name: attributes.text("hook_name") });
        }
        "hook_execution_complete" => {
            let Some(hook_event) = attributes.text("hook_event") else { return };
            let some = |key: &str| attributes.count(key).map(|count| count > 0);
            let bad = [some("num_blocking"), some("num_non_blocking_error"), some("num_cancelled")];
            let ok = bad.iter().any(Option::is_some).then(|| !bad.contains(&Some(true)));
            let body = Body::HookFinished {
                hook_event,
                name: attributes.text("hook_name"),
                duration_ms: attributes.number("total_duration_ms"),
                ok,
                blocked: some("num_blocking"),
            };
            say(at, body);
        }
        "compaction" => {
            let trigger = attributes.text("trigger");
            if let Some(took) = duration_ms {
                say(before(at, took), Body::CompactionStarted { trigger: trigger.clone() });
            }
            let body = Body::CompactionFinished {
                trigger,
                tokens_before: attributes.count("pre_tokens"),
                tokens_after: attributes.count("post_tokens"),
                duration_ms,
                ok: attributes.flag("success"),
            };
            say(at, body);
        }
        "mcp_server_connection" => {
            let status = attributes.text("status").unwrap_or_else(|| "?".to_owned());
            let transport = attributes.text("transport_type");
            say(at, Body::McpConnection { server: None, status, transport, duration_ms });
        }
        "internal_error" => {
            let what = attributes.text("error_name").unwrap_or_default();
            say(at, Body::Note { text: format!("Claude Code had an error of its own: {what}") });
        }
        _ => {}
    }
}

fn of_metric(metric: &opentelemetry_proto::tonic::metrics::v1::Metric, anchor: Anchor, out: &mut Vec<Event>) {
    let unit = Some(metric.unit.clone()).filter(|unit| !unit.is_empty());
    let mut say = |name: String, unit: Option<String>, value: f64, delta: bool, nanos: u64, attributes: Attributes| {
        if value.is_finite() {
            let at = anchor.at_nanos(nanos).unwrap_or(anchor.0);
            let names = attributes.names();
            let kept = Metric { name, unit, value, delta, attributes: without_names(attributes) };
            out.push(names.event(at, Source::Otel, Body::Metric(kept)));
        }
    };
    let is_delta = |temporality: i32| temporality == AggregationTemporality::Delta as i32;
    match &metric.data {
        Some(Data::Gauge(data)) => {
            for (value, point) in data.data_points.iter().filter_map(valued) {
                let attributes = Attributes(as_json(&point.attributes));
                say(metric.name.clone(), unit.clone(), value, false, point.time_unix_nano, attributes);
            }
        }
        Some(Data::Sum(data)) => {
            let delta = is_delta(data.aggregation_temporality);
            for (value, point) in data.data_points.iter().filter_map(valued) {
                let attributes = Attributes(as_json(&point.attributes));
                say(metric.name.clone(), unit.clone(), value, delta, point.time_unix_nano, attributes);
            }
        }
        // Of a distribution, how many there were and how much they add up to. Claude Code sends none.
        Some(Data::Histogram(data)) => {
            let delta = is_delta(data.aggregation_temporality);
            for point in &data.data_points {
                let attributes = || Attributes(as_json(&point.attributes));
                let count = format!("{}.count", metric.name);
                say(count, None, point.count as f64, delta, point.time_unix_nano, attributes());
                if let Some(sum) = point.sum {
                    let name = format!("{}.sum", metric.name);
                    say(name, unit.clone(), sum, delta, point.time_unix_nano, attributes());
                }
            }
        }
        _ => {}
    }
}

fn valued(point: &NumberDataPoint) -> Option<(f64, &NumberDataPoint)> {
    let value = match point.value.as_ref()? {
        number_data_point::Value::AsDouble(value) => *value,
        number_data_point::Value::AsInt(value) => *value as f64,
    };
    Some((value, point))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::otlp::Signal;
    use crate::otlp::allow::clean;
    use crate::otlp::decode::{Encoding, decode};
    use lab_core::Clock;
    use lab_core::clock::ManualClock;

    fn read(signal: Signal, body: &str) -> Vec<Event> {
        let (mut request, _) = decode(signal, Encoding::Json, body.as_bytes()).unwrap();
        clean(&mut request);
        events(&request, ManualClock::new().now())
    }

    #[test]
    fn the_spans_of_the_real_one() {
        let all = read(Signal::Traces, include_str!("../../tests/data/traces.json"));
        let count = |is: fn(&Body) -> bool| all.iter().filter(|event| is(&event.body)).count();
        assert_eq!(count(|body| matches!(body, Body::RequestStarted { .. })), 11);
        assert_eq!(count(|body| matches!(body, Body::RequestFirstEvent)), 11);
        assert_eq!(count(|body| matches!(body, Body::ToolStarted { .. })), 8);
        assert_eq!(count(|body| matches!(body, Body::Span(_))), 39);
        let agents: std::collections::BTreeSet<_> = all.iter().filter_map(|event| event.agent_id.as_ref()).collect();
        assert_eq!(agents.len(), 3);
        // A request begins before its first event, and by as much as the span says.
        let of = |id: &str, is: fn(&Body) -> bool| {
            all.iter().find(|event| event.request_id == Some(id.into()) && is(&event.body)).unwrap().at
        };
        let id = "req_sim_90b46749575ecd64";
        let first = of(id, |body| matches!(body, Body::RequestFirstEvent));
        let started = of(id, |body| matches!(body, Body::RequestStarted { .. }));
        let ttft = first.since(started).as_secs_f64() * 1000.0;
        assert!((44.0..60.0).contains(&ttft), "{ttft}");
    }

    #[test]
    fn the_events_of_the_real_one() {
        let all = read(Signal::Logs, include_str!("../../tests/data/logs.json"));
        let requests: Vec<_> = all
            .iter()
            .filter_map(|event| match &event.body {
                Body::RequestFinished(request) => Some((event, request)),
                _ => None,
            })
            .collect();
        assert_eq!(requests.len(), 11);
        assert_eq!(requests.iter().filter(|(event, _)| event.agent_id.is_some()).count(), 6);
        let usage: Usage = requests.iter().map(|(_, request)| request.usage).sum();
        assert_eq!(usage, Usage { input: 540, output: 309, cache_read: 27200, cache_write: 11500 });
        let cost: f64 = requests.iter().map(|(_, request)| request.cost_usd.unwrap()).sum();
        assert!((cost - 0.07128).abs() < 1e-9, "{cost}");
        // Written as texts, and numbers all the same.
        let tool = all.iter().find_map(|event| match &event.body {
            Body::ToolFinished { tool, ok, duration_ms, output, .. } => Some((tool, ok, duration_ms, output)),
            _ => None,
        });
        assert_eq!(tool, Some((&"Write".to_owned(), &Some(true), &Some(3.0), &Some(Sealed::size_only(121)))));
        assert_eq!(all.iter().filter(|event| matches!(event.body, Body::AgentFinished { .. })).count(), 3);
    }

    #[test]
    fn the_numbers_of_the_real_one() {
        let all = read(Signal::Metrics, include_str!("../../tests/data/metrics.json"));
        let output: f64 = all
            .iter()
            .filter_map(|event| match &event.body {
                Body::Metric(metric)
                    if metric.name == "claude_code.token.usage" && metric.attributes["type"] == "output" =>
                {
                    assert!(metric.delta);
                    Some(metric.value)
                }
                _ => None,
            })
            .sum();
        assert_eq!(output, 309.0);
    }

    #[test]
    fn a_try_that_was_cut_is_not_a_request() {
        let log = |status: &str| {
            let text = |key: &str, value: &str| format!(r#"{{"key":"{key}","value":{{"stringValue":"{value}"}}}}"#);
            let attributes =
                [text("event.name", "api_request"), text("request_status", status), text("request_id", "r")];
            let body = format!(
                r#"{{"resourceLogs":[{{"scopeLogs":[{{"logRecords":[{{"timeUnixNano":"5","attributes":[{}]}}]}}]}}]}}"#,
                attributes.join(",")
            );
            let mut all = read(Signal::Logs, &body);
            assert_eq!(all.len(), 1);
            let event = all.remove(0);
            let Body::RequestFailed(failed) = event.body else { panic!() };
            (event.request_id.is_some(), failed.last)
        };
        assert_eq!(log("failed"), (false, false));
        assert_eq!(log("cancelled"), (true, true));
    }

    #[test]
    fn times_that_make_no_sense_do_no_harm() {
        let body = r#"{"resourceSpans":[{"scopeSpans":[{"spans":[{"traceId":"","spanId":"","name":"claude_code.llm_request",
            "startTimeUnixNano":"18446744073709551615","endTimeUnixNano":"5",
            "attributes":[{"key":"ttft_ms","value":{"doubleValue":1e300}}]}]}]}]}"#;
        let all = read(Signal::Traces, body);
        assert_eq!(all.len(), 3);
        let Body::Span(span) = &all[2].body else { panic!() };
        assert_eq!((span.duration_ns, &span.parent_span_id), (0, &None));
    }
}
