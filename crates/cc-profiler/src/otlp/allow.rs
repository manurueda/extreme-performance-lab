//! What of the telemetry may be kept or sent on.
//!
//! There is a list of the attributes that we want, and everything else goes: who it is, what was asked, commands, paths,
//! errors with their words, and whatever comes tomorrow. What stays is looked through for secrets too.

use super::decode::{Request, value};
use opentelemetry_proto::tonic::common::v1::any_value::Value as Any;
use opentelemetry_proto::tonic::common::v1::{AnyValue, InstrumentationScope, KeyValue};
use opentelemetry_proto::tonic::metrics::v1::metric::Data;
use opentelemetry_proto::tonic::resource::v1::Resource;

/// The attributes that stay, in order.
const KEEP: &[&str] = &[
    "additional_context_chars",
    "agent.name",
    "agent.source",
    "agent_id",
    "agent_type",
    "app.version",
    "attempt",
    "bash_argv0",
    "bash_command_class",
    "cache_creation_1h_tokens",
    "cache_creation_5m_tokens",
    "cache_creation_tokens",
    "cache_outcome",
    "cache_read_tokens",
    "cache_ttl",
    "canonical_model",
    "category",
    "classifier_verdict",
    "client_request_id",
    "context_window_size",
    "cost_usd",
    "cost_usd_micros",
    "decision",
    "decision_source",
    "decision_type",
    "duration_ms",
    "effort",
    "enabled_via",
    "error.type",
    "error_class",
    "error_code",
    "error_name",
    "error_type",
    "event.name",
    "event.sequence",
    "event.timestamp",
    "fast_mode",
    "final_model",
    "first_content_ms",
    "from_mode",
    "gen_ai.agent.id",
    "gen_ai.agent.name",
    "gen_ai.conversation.id",
    "gen_ai.operation.name",
    "gen_ai.provider.name",
    "gen_ai.request.max_tokens",
    "gen_ai.request.model",
    "gen_ai.request.reasoning.level",
    "gen_ai.request.stream",
    "gen_ai.response.finish_reasons",
    "gen_ai.response.id",
    "gen_ai.response.model",
    "gen_ai.response.time_to_first_chunk",
    "gen_ai.system",
    "gen_ai.token.type",
    "gen_ai.tool.call.id",
    "gen_ai.tool.name",
    "gen_ai.tool.type",
    "gen_ai.usage.cache_creation.input_tokens",
    "gen_ai.usage.cache_read.input_tokens",
    "gen_ai.usage.cache_write.input_tokens",
    "gen_ai.usage.input_tokens",
    "gen_ai.usage.output_tokens",
    "gen_ai.usage.reasoning.output_tokens",
    "has_category",
    "hook_event",
    "hook_name",
    "hook_source",
    "hook_type",
    "host.arch",
    "http.request.method",
    "http.response.status_code",
    "input_tokens",
    "interaction.duration_ms",
    "interaction.sequence",
    "is_async",
    "is_built_in",
    "language",
    "llm_request.context",
    "managed_only",
    "mcp_server.name",
    "mcp_tool.name",
    "model",
    "model_swapped",
    "num_blocking",
    "num_cancelled",
    "num_hooks",
    "num_non_blocking_error",
    "num_success",
    "os.type",
    "os.version",
    "output_tokens",
    "parent.source",
    "parent_agent_id",
    "permission_mode",
    "post_tokens",
    "pre_tokens",
    "prompt.id",
    "prompt_length",
    "query_source",
    "query_source_safe",
    "refusal_category",
    "request_id",
    "request_status",
    "response.has_tool_call",
    "response_length",
    "server_scope",
    "service.name",
    "service.version",
    "session.id",
    "source",
    "span.type",
    "speed",
    "start_type",
    "status",
    "status_code",
    "stdout_chars",
    "stop_reason",
    "success",
    "to_mode",
    "tool_input_size_bytes",
    "tool_name",
    "tool_name_safe",
    "tool_result_size_bytes",
    "tool_source",
    "tool_use_id",
    "total_attempts",
    "total_duration_ms",
    "total_retry_duration_ms",
    "total_tokens",
    "total_tool_uses",
    "transport_type",
    "trigger",
    "ttft_ms",
    "type",
    "user_prompt_length",
    "workflow.run_id",
];

/// The longest text that an attribute may have. What we keep are names.
const LONGEST: usize = 200;

/// Whether an attribute with this name may stay.
pub fn allowed(name: &str) -> bool {
    KEEP.binary_search(&name).is_ok()
}

/// Takes out of a request everything that is not on the list.
pub fn clean(request: &mut Request) {
    match request {
        Request::Traces(all) => {
            for group in &mut all.resource_spans {
                resource(&mut group.resource);
                group.schema_url.clear();
                for scope in &mut group.scope_spans {
                    scope.scope.iter_mut().for_each(library);
                    scope.schema_url.clear();
                    for span in &mut scope.spans {
                        words(&mut span.name);
                        // Whatever anybody put there to go along with the trace.
                        span.trace_state.clear();
                        attributes(&mut span.attributes);
                        for event in &mut span.events {
                            words(&mut event.name);
                            attributes(&mut event.attributes);
                        }
                        for link in &mut span.links {
                            link.trace_state.clear();
                            attributes(&mut link.attributes);
                        }
                        // The words of an error. That there was one stays.
                        span.status.iter_mut().for_each(|status| status.message.clear());
                    }
                }
            }
        }
        Request::Logs(all) => {
            for group in &mut all.resource_logs {
                resource(&mut group.resource);
                group.schema_url.clear();
                for scope in &mut group.scope_logs {
                    scope.scope.iter_mut().for_each(library);
                    scope.schema_url.clear();
                    for record in &mut scope.log_records {
                        attributes(&mut record.attributes);
                        words(&mut record.severity_text);
                        words(&mut record.event_name);
                        // The body of an event of Claude Code is its name. Any other can be anything.
                        let name =
                            record.attributes.iter().find(|one| one.key == "event.name").and_then(|one| text(one));
                        let is_name = matches!(
                            (&record.body, name),
                            (Some(AnyValue { value: Some(Any::StringValue(body)) }), Some(name))
                                if body.strip_prefix("claude_code.").unwrap_or(body) == name
                        );
                        if !is_name {
                            record.body = None;
                        }
                    }
                }
            }
        }
        Request::Metrics(all) => {
            for group in &mut all.resource_metrics {
                resource(&mut group.resource);
                group.schema_url.clear();
                for scope in &mut group.scope_metrics {
                    scope.scope.iter_mut().for_each(library);
                    scope.schema_url.clear();
                    for metric in &mut scope.metrics {
                        words(&mut metric.name);
                        words(&mut metric.unit);
                        metric.description.clear();
                        attributes(&mut metric.metadata);
                        // An exemplar is one case, with whatever was not good for a label.
                        match &mut metric.data {
                            Some(Data::Gauge(data)) => number_points(&mut data.data_points),
                            Some(Data::Sum(data)) => number_points(&mut data.data_points),
                            Some(Data::Histogram(data)) => data.data_points.iter_mut().for_each(|point| {
                                attributes(&mut point.attributes);
                                point.exemplars.clear();
                            }),
                            Some(Data::ExponentialHistogram(data)) => data.data_points.iter_mut().for_each(|point| {
                                attributes(&mut point.attributes);
                                point.exemplars.clear();
                            }),
                            Some(Data::Summary(data)) => {
                                data.data_points.iter_mut().for_each(|point| attributes(&mut point.attributes));
                            }
                            None => {}
                        }
                    }
                }
            }
        }
    }
}

fn number_points(points: &mut [opentelemetry_proto::tonic::metrics::v1::NumberDataPoint]) {
    for point in points {
        attributes(&mut point.attributes);
        point.exemplars.clear();
    }
}

fn resource(resource: &mut Option<Resource>) {
    if let Some(resource) = resource {
        attributes(&mut resource.attributes);
        resource.entity_refs.clear();
    }
}

/// Which library says it.
fn library(scope: &mut InstrumentationScope) {
    words(&mut scope.name);
    words(&mut scope.version);
    attributes(&mut scope.attributes);
}

fn words(text: &mut String) {
    if text.len() > LONGEST {
        let end = (0..=LONGEST).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0);
        text.truncate(end);
    }
    let clean = lab_core::private::scrub(text);
    if clean != *text {
        *text = clean;
    }
}

fn attributes(all: &mut Vec<KeyValue>) {
    all.retain_mut(|one| {
        if !allowed(&one.key) {
            return false;
        }
        if one.key == "bash_argv0" {
            // The name of a program that everybody knows, and not where somebody has it.
            return text(one).is_some_and(|name| {
                name.len() <= 32 && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"._+-".contains(&byte))
            });
        }
        match one.value.as_mut().and_then(|value| value.value.as_mut()) {
            Some(Any::StringValue(text)) if text.len() > LONGEST => false,
            Some(Any::StringValue(text)) => {
                words(text);
                true
            }
            Some(Any::ArrayValue(list)) => {
                list.values.truncate(32);
                list.values.retain(|one| matches!(&one.value, Some(Any::StringValue(text)) if text.len() <= LONGEST));
                for one in &mut list.values {
                    if let Some(Any::StringValue(text)) = &mut one.value {
                        words(text);
                    }
                }
                true
            }
            Some(Any::BoolValue(_) | Any::IntValue(_) | Any::DoubleValue(_)) => true,
            _ => false,
        }
    });
}

fn text(one: &KeyValue) -> Option<&str> {
    match one.value.as_ref()?.value.as_ref()? {
        Any::StringValue(text) => Some(text),
        _ => None,
    }
}

/// The attributes as JSON.
pub(crate) fn as_json(all: &[KeyValue]) -> std::collections::BTreeMap<String, serde_json::Value> {
    all.iter().filter_map(|one| Some((one.key.clone(), value(one.value.as_ref()?)?))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::otlp::Signal;
    use crate::otlp::decode::{Encoding, decode};

    #[test]
    fn the_list_is_in_order_and_has_nobody_in_it() {
        assert!(KEEP.windows(2).all(|two| two[0] < two[1]), "{:?}", KEEP.windows(2).find(|two| two[0] >= two[1]));
        for private in [
            "user.id",
            "user.email",
            "user.account_uuid",
            "user.account_id",
            "organization.id",
            "host.name",
            "host.id",
            "prompt",
            "prompt_text",
            "user_prompt",
            "response",
            "tool_input",
            "tool_parameters",
            "full_command",
            "error",
            "file_path",
            "workspace.host_paths",
            "body",
            "body_ref",
            "vcs.repository.url.full",
            "terminal.type",
            "gen_ai.input.messages",
            "gen_ai.output.messages",
            "gen_ai.tool.call.arguments",
            "new_context",
        ] {
            assert!(!allowed(private), "{private}");
        }
    }

    #[test]
    fn nothing_private_of_the_real_one_stays() {
        for (signal, body) in [
            (Signal::Traces, include_str!("../../tests/data/traces.json")),
            (Signal::Logs, include_str!("../../tests/data/logs.json")),
            (Signal::Metrics, include_str!("../../tests/data/metrics.json")),
        ] {
            // Somebody who has turned on everything that can be turned on.
            let body = body
                .replace("<REDACTED>", "my secret plan")
                .replace(r#""key":"canonical_model""#, r#""key":"user.email""#);
            assert!(body.contains("user.id"));
            let (mut request, _) = decode(signal, Encoding::Json, body.as_bytes()).unwrap();
            clean(&mut request);
            let left = format!("{request:?}");
            for private in ["user.id", "user.email", "terminal.type", "secret plan", "key: \"user_prompt\""] {
                assert!(!left.contains(private), "{signal:?} has {private}");
            }
            assert!(left.contains("session.id"));
        }
    }

    #[test]
    fn what_is_next_to_the_attributes_is_looked_at_too() {
        let private = "/Users/jane/plan";
        let logs = format!(
            r#"{{"resourceLogs":[{{"schemaUrl":"{private}","scopeLogs":[{{"schemaUrl":"{private}",
                "scope":{{"name":"{private}","version":"{private}"}},
                "logRecords":[{{"severityText":"{private}","eventName":"{private}"}}]}}]}}]}}"#
        );
        let metrics = format!(
            r#"{{"resourceMetrics":[{{"scopeMetrics":[{{"metrics":[{{"name":"x","unit":"{private}",
                "description":"{private}"}}]}}]}}]}}"#
        );
        for (signal, body) in [(Signal::Logs, logs), (Signal::Metrics, metrics)] {
            let (mut request, _) = decode(signal, Encoding::Json, body.as_bytes()).unwrap();
            assert!(format!("{request:?}").contains("jane"));
            clean(&mut request);
            assert!(!format!("{request:?}").contains("jane"), "{request:?}");
        }
    }

    #[test]
    fn the_words_of_an_error_go_and_the_error_stays() {
        let body = r#"{"resourceSpans":[{"scopeSpans":[{"spans":[{"traceId":"0af7651916cd43dd8448eb211c80319c",
            "spanId":"b7ad6b7169203331","name":"GET of jane@example.com","startTimeUnixNano":"1","endTimeUnixNano":"2",
            "status":{"code":2,"message":"no such file /Users/jane/x"},
            "attributes":[{"key":"bash_argv0","value":{"stringValue":"/Users/jane/bin/tool"}},
                          {"key":"tool_name","value":{"stringValue":"Bash"}},
                          {"key":"model","value":{"kvlistValue":{"values":[]}}}]}]}]}]}"#;
        let (mut request, _) = decode(Signal::Traces, Encoding::Json, body.as_bytes()).unwrap();
        clean(&mut request);
        let Request::Traces(all) = request else { panic!() };
        let span = &all.resource_spans[0].scope_spans[0].spans[0];
        assert_eq!(span.name, "GET of <email>");
        assert_eq!((span.status.as_ref().unwrap().code, span.status.as_ref().unwrap().message.as_str()), (2, ""));
        assert_eq!(span.attributes.len(), 1);
    }
}
