use opentelemetry::{KeyValue, global, trace::TracerProvider as _};
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_otlp::{LogExporter, MetricExporter, SpanExporter, WithExportConfig};
use opentelemetry_sdk::{
    Resource, logs::SdkLoggerProvider, metrics::SdkMeterProvider, trace::SdkTracerProvider,
};
use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

pub(crate) struct TelemetryGuard {
    tracer: Option<SdkTracerProvider>,
    logger: Option<SdkLoggerProvider>,
    meter: Option<SdkMeterProvider>,
}

impl TelemetryGuard {
    pub(crate) fn shutdown(self) {
        if let Some(p) = self.tracer {
            p.shutdown().ok();
        }
        if let Some(p) = self.logger {
            p.shutdown().ok();
        }
        if let Some(p) = self.meter {
            p.shutdown().ok();
        }
    }
}

pub(crate) fn init_telemetry(otlp_endpoint: Option<&str>) -> TelemetryGuard {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,sqlx::query=warn"));

    let Some(endpoint) = otlp_endpoint else {
        tracing_subscriber::registry()
            .with(filter)
            .with(tracing_subscriber::fmt::layer().compact())
            .init();
        return TelemetryGuard {
            tracer: None,
            logger: None,
            meter: None,
        };
    };

    let resource = Resource::builder()
        .with_service_name("mcps")
        .with_attribute(KeyValue::new("service.version", env!("CARGO_PKG_VERSION")))
        .build();

    let tracer = SpanExporter::builder()
        .with_tonic()
        .with_endpoint(endpoint)
        .build()
        .ok()
        .map(|exp| {
            let provider = SdkTracerProvider::builder()
                .with_resource(resource.clone())
                .with_batch_exporter(exp)
                .build();
            global::set_tracer_provider(provider.clone());
            provider
        });

    let logger = LogExporter::builder()
        .with_tonic()
        .with_endpoint(endpoint)
        .build()
        .ok()
        .map(|exp| {
            SdkLoggerProvider::builder()
                .with_resource(resource.clone())
                .with_batch_exporter(exp)
                .build()
        });

    let meter = MetricExporter::builder()
        .with_tonic()
        .with_endpoint(endpoint)
        .build()
        .ok()
        .map(|exp| {
            let provider = SdkMeterProvider::builder()
                .with_resource(resource)
                .with_periodic_exporter(exp)
                .build();
            global::set_meter_provider(provider.clone());
            provider
        });

    let otel_trace_layer = tracer
        .as_ref()
        .map(|p| tracing_opentelemetry::layer().with_tracer(p.tracer("mcps")));
    let otel_log_layer = logger.as_ref().map(OpenTelemetryTracingBridge::new);

    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer().json())
        .with(otel_trace_layer)
        .with(otel_log_layer)
        .init();

    TelemetryGuard {
        tracer,
        logger,
        meter,
    }
}

pub(crate) fn current_trace_id() -> Option<String> {
    use opentelemetry::trace::TraceContextExt;
    use tracing_opentelemetry::OpenTelemetrySpanExt;

    let ctx = tracing::Span::current().context();
    let span_ref = ctx.span();
    let sc = span_ref.span_context();
    if sc.is_valid() {
        Some(sc.trace_id().to_string())
    } else {
        None
    }
}
