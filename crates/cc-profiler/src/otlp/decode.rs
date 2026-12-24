//! From bytes to what they say, and back.

use super::Signal;
use opentelemetry_proto::tonic::collector::logs::v1::ExportLogsServiceRequest;
use opentelemetry_proto::tonic::collector::metrics::v1::ExportMetricsServiceRequest;
use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
use opentelemetry_proto::tonic::common::v1::AnyValue;
use opentelemetry_proto::tonic::common::v1::any_value::Value as Any;
use opentelemetry_proto::tonic::metrics::v1::metric::Data;
use prost::Message;
use serde_json::Value;

/// How it was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// `application/x-protobuf`
    Protobuf,
    /// `application/json`
    Json,
}

impl Encoding {
    /// What this `Content-Type` means. Nothing if it is neither of the two.
    pub fn of(content_type: &str) -> Option<Self> {
        match content_type.split(';').next()?.trim().to_ascii_lowercase().as_str() {
            "application/x-protobuf" => Some(Self::Protobuf),
            "application/json" => Some(Self::Json),
            _ => None,
        }
    }

    /// And the other way around.
    pub fn content_type(self) -> &'static str {
        match self {
            Self::Protobuf => "application/x-protobuf",
            Self::Json => "application/json",
        }
    }
}

/// What somebody sent.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Spans.
    Traces(ExportTraceServiceRequest),
    /// Events.
    Logs(ExportLogsServiceRequest),
    /// Numbers.
    Metrics(ExportMetricsServiceRequest),
}

/// Reads what somebody sent, and says how many numbers of it had nothing that could be read.
///
/// For JSON that count matters: the decoder leaves out the data of a metric that it does not understand, and says nothing.
pub fn decode(signal: Signal, encoding: Encoding, body: &[u8]) -> Result<(Request, u64), String> {
    fn read<T: Message + Default + serde::de::DeserializeOwned>(encoding: Encoding, body: &[u8]) -> Result<T, String> {
        match encoding {
            Encoding::Protobuf => T::decode(body).map_err(|problem| problem.to_string()),
            Encoding::Json => serde_json::from_slice(body).map_err(|problem| problem.to_string()),
        }
    }
    Ok(match signal {
        Signal::Traces => (Request::Traces(read(encoding, body)?), 0),
        Signal::Logs => (Request::Logs(read(encoding, body)?), 0),
        Signal::Metrics => {
            let request: ExportMetricsServiceRequest = read(encoding, body)?;
            let metrics = request.resource_metrics.iter().flat_map(|group| &group.scope_metrics);
            let empty = metrics.flat_map(|scope| &scope.metrics).map(|metric| match &metric.data {
                None => 1,
                Some(Data::Gauge(data)) => data.data_points.iter().filter(|point| point.value.is_none()).count() as u64,
                Some(Data::Sum(data)) => data.data_points.iter().filter(|point| point.value.is_none()).count() as u64,
                Some(_) => 0,
            });
            let empty = empty.sum();
            (Request::Metrics(request), empty)
        }
    })
}

impl Request {
    /// As protobuf.
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Traces(request) => request.encode_to_vec(),
            Self::Logs(request) => request.encode_to_vec(),
            Self::Metrics(request) => request.encode_to_vec(),
        }
    }
}

/// A value as JSON. Nothing for what we never keep: objects and bytes.
pub(crate) fn value(value: &AnyValue) -> Option<Value> {
    Some(match value.value.as_ref()? {
        Any::StringValue(text) => Value::from(text.as_str()),
        Any::BoolValue(yes) => Value::from(*yes),
        Any::IntValue(number) => Value::from(*number),
        Any::DoubleValue(number) => serde_json::Number::from_f64(*number).map(Value::Number)?,
        Any::ArrayValue(all) => all.values.iter().filter_map(self::value).collect(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn both_ways_of_writing_say_the_same() {
        for (signal, body) in [
            (Signal::Traces, include_str!("../../tests/data/traces.json")),
            (Signal::Logs, include_str!("../../tests/data/logs.json")),
            (Signal::Metrics, include_str!("../../tests/data/metrics.json")),
        ] {
            let (request, empty) = decode(signal, Encoding::Json, body.as_bytes()).unwrap();
            assert_eq!(empty, 0);
            assert_eq!(decode(signal, Encoding::Protobuf, &request.encode()).unwrap(), (request, 0));
        }
    }

    #[test]
    fn a_number_that_nobody_can_read_is_counted() {
        let body = r#"{"resourceMetrics":[{"scopeMetrics":[{"metrics":[
            {"name":"good","sum":{"dataPoints":[{"asInt":"3","timeUnixNano":"1"}],"aggregationTemporality":1}},
            {"name":"bad","gauge":{"dataPoints":[{"asDouble":"NaN","timeUnixNano":"1"}]}}]}]}]}"#;
        assert_eq!(decode(Signal::Metrics, Encoding::Json, body.as_bytes()).unwrap().1, 1);
    }

    #[test]
    fn content_types() {
        assert_eq!(Encoding::of("application/json; charset=utf-8"), Some(Encoding::Json));
        assert_eq!(Encoding::of("Application/X-Protobuf"), Some(Encoding::Protobuf));
        assert_eq!(Encoding::of("text/plain"), None);
    }

    proptest! {
        #[test]
        fn rubbish_is_an_error_and_not_a_panic(body in proptest::collection::vec(any::<u8>(), 0..300)) {
            for signal in Signal::ALL {
                let _ = decode(signal, Encoding::Protobuf, &body);
                let _ = decode(signal, Encoding::Json, &body);
            }
        }
    }
}
