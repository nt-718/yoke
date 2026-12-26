//! OTLP/HTTP protobufのmetricsをdecodeし、Sumのdata pointを取り出す。
//! aggregation_temporality・属性・開始/終了時刻を保持し、解釈は観測パイプラインで行う。
//! logs（イベント）からは、権限モードの変化（`permission_mode_changed`）だけを取り出す（DEC-20261202-confirm-mode-switch）。

use opentelemetry_proto::tonic::collector::metrics::v1::ExportMetricsServiceRequest;
use opentelemetry_proto::tonic::common::v1::{AnyValue, KeyValue, any_value};
use opentelemetry_proto::tonic::metrics::v1::{
    AggregationTemporality, metric::Data, number_data_point,
};
use prost::Message;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Temporality {
    Delta,
    Cumulative,
    Unspecified,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OtlpPoint {
    pub metric: String,
    pub unit: String,
    pub resource: BTreeMap<String, String>,
    pub attributes: BTreeMap<String, String>,
    pub start_ns: u64,
    pub time_ns: u64,
    pub value: f64,
    pub is_int: bool,
    pub temporality: Temporality,
    pub monotonic: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Decoded {
    pub points: Vec<OtlpPoint>,
    /// 対象外のmetric名（受信確認・診断用）
    pub other_metrics: Vec<String>,
}

fn any_to_string(v: &Option<AnyValue>) -> String {
    match v.as_ref().and_then(|a| a.value.as_ref()) {
        Some(any_value::Value::StringValue(s)) => s.clone(),
        Some(any_value::Value::BoolValue(b)) => b.to_string(),
        Some(any_value::Value::IntValue(i)) => i.to_string(),
        Some(any_value::Value::DoubleValue(d)) => d.to_string(),
        Some(_) => "<complex>".into(),
        None => String::new(),
    }
}

fn attrs(kv: &[KeyValue]) -> BTreeMap<String, String> {
    kv.iter()
        .map(|k| (k.key.clone(), any_to_string(&k.value)))
        .collect()
}

/// 指定したmetric名（prefix一致）のSumのみ取り出す。
pub fn decode_metrics(bytes: &[u8], wanted_prefix: &str) -> Result<Decoded, String> {
    let req =
        ExportMetricsServiceRequest::decode(bytes).map_err(|e| format!("protobuf decode: {e}"))?;
    let mut out = Decoded::default();
    for rm in &req.resource_metrics {
        let resource = rm
            .resource
            .as_ref()
            .map(|r| attrs(&r.attributes))
            .unwrap_or_default();
        for sm in &rm.scope_metrics {
            for m in &sm.metrics {
                if !m.name.starts_with(wanted_prefix) {
                    out.other_metrics.push(m.name.clone());
                    continue;
                }
                let Some(Data::Sum(sum)) = &m.data else {
                    out.other_metrics.push(m.name.clone());
                    continue;
                };
                let temporality =
                    match AggregationTemporality::try_from(sum.aggregation_temporality) {
                        Ok(AggregationTemporality::Delta) => Temporality::Delta,
                        Ok(AggregationTemporality::Cumulative) => Temporality::Cumulative,
                        _ => Temporality::Unspecified,
                    };
                for dp in &sum.data_points {
                    let (value, is_int) = match dp.value {
                        Some(number_data_point::Value::AsInt(i)) => (i as f64, true),
                        Some(number_data_point::Value::AsDouble(d)) => (d, false),
                        None => continue,
                    };
                    out.points.push(OtlpPoint {
                        metric: m.name.clone(),
                        unit: m.unit.clone(),
                        resource: resource.clone(),
                        attributes: attrs(&dp.attributes),
                        start_ns: dp.start_time_unix_nano,
                        time_ns: dp.time_unix_nano,
                        value,
                        is_int,
                        temporality,
                        monotonic: sum.is_monotonic,
                    });
                }
            }
        }
    }
    Ok(out)
}

/// Claude Code の権限モードの変化（OTLP logs の `permission_mode_changed` イベント。DEC-20261202-confirm-mode-switch）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeChange {
    pub to: String,
    pub from: Option<String>,
    /// セッション内のイベントの通し番号（`event.sequence`。順序の確認に使う）
    pub seq: Option<i64>,
    /// 何で変わったか（shift_tab など）
    pub trigger: Option<String>,
    /// 送り元のrun（resource の `yoke.run_id`。別runのデータを混ぜないための確認）
    pub run: Option<String>,
}

const MODE_EVENT: &str = "permission_mode_changed";

/// logs から権限モードの変化だけを取り出す（通し番号の順）。ほかのイベント（プロンプトの長さ・API呼出など）は読まずに捨てる。
pub fn decode_mode_changes(bytes: &[u8]) -> Result<Vec<ModeChange>, String> {
    use opentelemetry_proto::tonic::collector::logs::v1::ExportLogsServiceRequest;
    let req =
        ExportLogsServiceRequest::decode(bytes).map_err(|e| format!("protobuf decode: {e}"))?;
    let mut out = vec![];
    for rl in &req.resource_logs {
        let run = rl
            .resource
            .as_ref()
            .and_then(|r| r.attributes.iter().find(|kv| kv.key == "yoke.run_id"))
            .map(|kv| any_to_string(&kv.value));
        for sl in &rl.scope_logs {
            for r in &sl.log_records {
                let a = |k: &str| {
                    r.attributes
                        .iter()
                        .find(|kv| kv.key == k)
                        .map(|kv| any_to_string(&kv.value))
                        .filter(|v| !v.is_empty())
                };
                let body = any_to_string(&r.body);
                let is_mode = a("event.name").as_deref() == Some(MODE_EVENT)
                    || body == format!("claude_code.{MODE_EVENT}");
                if !is_mode {
                    continue;
                }
                let Some(to) = a("to_mode") else {
                    continue;
                };
                out.push(ModeChange {
                    to,
                    from: a("from_mode"),
                    seq: a("event.sequence").and_then(|s| s.parse().ok()),
                    trigger: a("trigger"),
                    run: run.clone(),
                });
            }
        }
    }
    out.sort_by_key(|m| m.seq.unwrap_or(i64::MAX));
    Ok(out)
}

/// テスト・fixture用：イベント（名前と文字の属性・通し番号）を含む logs のリクエストをencodeする。
pub fn encode_log_fixture(
    run_id: &str,
    events: &[(&str, &[(&str, &str)], Option<i64>)],
) -> Vec<u8> {
    use opentelemetry_proto::tonic::collector::logs::v1::ExportLogsServiceRequest;
    use opentelemetry_proto::tonic::logs::v1::{LogRecord, ResourceLogs, ScopeLogs};
    use opentelemetry_proto::tonic::resource::v1::Resource;
    let s = |v: &str| {
        Some(AnyValue {
            value: Some(any_value::Value::StringValue(v.to_string())),
        })
    };
    let records = events
        .iter()
        .map(|(name, attrs, seq)| {
            let mut kv: Vec<KeyValue> = attrs
                .iter()
                .map(|(k, v)| KeyValue {
                    key: k.to_string(),
                    value: s(v),
                })
                .collect();
            kv.push(KeyValue {
                key: "event.name".into(),
                value: s(name),
            });
            if let Some(n) = seq {
                kv.push(KeyValue {
                    key: "event.sequence".into(),
                    value: Some(AnyValue {
                        value: Some(any_value::Value::IntValue(*n)),
                    }),
                });
            }
            LogRecord {
                body: s(&format!("claude_code.{name}")),
                attributes: kv,
                ..Default::default()
            }
        })
        .collect();
    ExportLogsServiceRequest {
        resource_logs: vec![ResourceLogs {
            resource: Some(Resource {
                attributes: vec![KeyValue {
                    key: "yoke.run_id".into(),
                    value: s(run_id),
                }],
                ..Default::default()
            }),
            scope_logs: vec![ScopeLogs {
                log_records: records,
                ..Default::default()
            }],
            ..Default::default()
        }],
    }
    .encode_to_vec()
}

/// テスト・fixture用：Sumを1つ含むリクエストをencodeする。
pub fn encode_fixture(
    resource: &[(&str, &str)],
    metric: &str,
    unit: &str,
    temporality: Temporality,
    points: &[(&[(&str, &str)], u64, u64, f64)],
) -> Vec<u8> {
    use opentelemetry_proto::tonic::metrics::v1::{
        Metric, NumberDataPoint, ResourceMetrics, ScopeMetrics, Sum,
    };
    use opentelemetry_proto::tonic::resource::v1::Resource;
    let kv = |pairs: &[(&str, &str)]| -> Vec<KeyValue> {
        pairs
            .iter()
            .map(|(k, v)| KeyValue {
                key: k.to_string(),
                value: Some(AnyValue {
                    value: Some(any_value::Value::StringValue(v.to_string())),
                }),
            })
            .collect()
    };
    let req = ExportMetricsServiceRequest {
        resource_metrics: vec![ResourceMetrics {
            resource: Some(Resource {
                attributes: kv(resource),
                ..Default::default()
            }),
            scope_metrics: vec![ScopeMetrics {
                metrics: vec![Metric {
                    name: metric.into(),
                    unit: unit.into(),
                    data: Some(Data::Sum(Sum {
                        aggregation_temporality: match temporality {
                            Temporality::Delta => AggregationTemporality::Delta as i32,
                            Temporality::Cumulative => AggregationTemporality::Cumulative as i32,
                            Temporality::Unspecified => 0,
                        },
                        is_monotonic: true,
                        data_points: points
                            .iter()
                            .map(|(a, s, t, v)| NumberDataPoint {
                                attributes: kv(a),
                                start_time_unix_nano: *s,
                                time_unix_nano: *t,
                                value: Some(if unit == "USD" {
                                    number_data_point::Value::AsDouble(*v)
                                } else {
                                    number_data_point::Value::AsInt(*v as i64)
                                }),
                                ..Default::default()
                            })
                            .collect(),
                    })),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
    };
    req.encode_to_vec()
}

#[cfg(test)]
mod tests {

    #[test]
    fn mode_changes_are_the_only_events_read_from_logs() {
        let body = encode_log_fixture(
            "run_1",
            &[
                (
                    "user_prompt",
                    &[("prompt", "<REDACTED>"), ("prompt_length", "9")],
                    Some(6),
                ),
                (
                    "permission_mode_changed",
                    &[
                        ("from_mode", "acceptEdits"),
                        ("to_mode", "plan"),
                        ("trigger", "shift_tab"),
                    ],
                    Some(12),
                ),
                (
                    "permission_mode_changed",
                    &[
                        ("from_mode", "default"),
                        ("to_mode", "acceptEdits"),
                        ("trigger", "shift_tab"),
                    ],
                    Some(11),
                ),
                ("api_request", &[("model", "m")], Some(7)),
                // 行き先のないものは使わない
                (
                    "permission_mode_changed",
                    &[("from_mode", "plan")],
                    Some(13),
                ),
            ],
        );
        let m = decode_mode_changes(&body).unwrap();
        assert_eq!(
            m,
            vec![
                ModeChange {
                    to: "acceptEdits".into(),
                    from: Some("default".into()),
                    seq: Some(11),
                    trigger: Some("shift_tab".into()),
                    run: Some("run_1".into())
                },
                ModeChange {
                    to: "plan".into(),
                    from: Some("acceptEdits".into()),
                    seq: Some(12),
                    trigger: Some("shift_tab".into()),
                    run: Some("run_1".into())
                },
            ]
        );
        assert!(decode_mode_changes(b"not protobuf").is_err());
    }

    use super::*;

    #[test]
    fn round_trip_sum_points() {
        let bytes = encode_fixture(
            &[("service.name", "claude-code"), ("yoke.run_id", "run_1")],
            "claude_code.token.usage",
            "tokens",
            Temporality::Delta,
            &[(&[("type", "input"), ("model", "m")], 1, 2, 42.0)],
        );
        let d = decode_metrics(&bytes, "claude_code.").unwrap();
        assert_eq!(d.points.len(), 1);
        let p = &d.points[0];
        assert_eq!(p.temporality, Temporality::Delta);
        assert_eq!(p.attributes.get("type").unwrap(), "input");
        assert_eq!(p.resource.get("yoke.run_id").unwrap(), "run_1");
        assert_eq!(p.value, 42.0);
        assert!(decode_metrics(b"\xff\xff\xff", "x").is_err());
    }
}
