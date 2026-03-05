use std::time::{Duration, Instant};

use agi::shell::{ShellRequest, run_shell};
use anyhow::Context;
use modal_rs::{App, AppOptions, ModalClient};

const DEFAULT_APP_NAME: &str = "agi";
const DEFAULT_ENVIRONMENT: &str = "main";
const DEFAULT_TASK_WAIT_TIMEOUT_SECS: f32 = 50.0;
const RUN_TIMEOUT: Duration = Duration::from_secs(120);
const WARMUP_RUNS: usize = 1;
const BENCHMARK_RUNS: usize = 3;
const BENCHMARK_PAYLOAD_BYTES: usize = 8_192;
const BENCHMARK_SCRIPT: &str = "head -c 8192 /dev/zero";

#[tokio::test]
#[ignore = "requires live Modal credentials and sandbox id"]
async fn integration_benchmark_non_interactive_shell() -> anyhow::Result<()> {
    let sandbox_id = std::env::var("AGI_INTEGRATION_BENCH_SANDBOX_ID").context(
        "set AGI_INTEGRATION_BENCH_SANDBOX_ID to a running sandbox id (for example sb-...)",
    )?;
    let app_name =
        std::env::var("AGI_INTEGRATION_BENCH_APP").unwrap_or_else(|_| DEFAULT_APP_NAME.to_string());
    let environment = std::env::var("AGI_INTEGRATION_BENCH_ENV")
        .unwrap_or_else(|_| DEFAULT_ENVIRONMENT.to_string());

    let mut client = ModalClient::connect()
        .await
        .context("failed to connect Modal client for integration benchmark")?;
    let app = client
        .apps()
        .from_name(&app_name, &environment, AppOptions::default())
        .await
        .with_context(|| {
            format!(
                "failed to resolve app '{}' in environment '{}' for integration benchmark",
                app_name, environment
            )
        })?;

    for _ in 0..WARMUP_RUNS {
        let elapsed = run_benchmark_iteration(&mut client, &app, &sandbox_id).await?;
        eprintln!(
            "integration benchmark warmup run: elapsed_ms={}",
            elapsed.as_millis()
        );
    }

    let mut samples = Vec::with_capacity(BENCHMARK_RUNS);
    for _ in 0..BENCHMARK_RUNS {
        samples.push(run_benchmark_iteration(&mut client, &app, &sandbox_id).await?);
    }
    samples.sort_unstable();

    let total_secs = samples.iter().map(Duration::as_secs_f64).sum::<f64>();
    let avg_secs = total_secs / samples.len() as f64;
    let median = samples[samples.len() / 2];
    let p90_index = ((samples.len() as f64 * 0.9).ceil() as usize)
        .saturating_sub(1)
        .min(samples.len() - 1);
    let p90 = samples[p90_index];

    let throughput_mib_per_sec =
        (BENCHMARK_PAYLOAD_BYTES as f64 / (1024.0 * 1024.0)) / avg_secs.max(0.000_001);
    let ns_per_mb = (avg_secs * 1_000_000_000.0) / (BENCHMARK_PAYLOAD_BYTES as f64 / 1_000_000.0);
    let output_path = std::env::var("AGI_INTEGRATION_BENCH_OUTPUT")
        .unwrap_or_else(|_| "/tmp/agi_shell_integration_benchmark.json".to_string());

    let summary = serde_json::json!({
        "sandbox_id": sandbox_id,
        "app": app_name,
        "environment": environment,
        "runs": BENCHMARK_RUNS,
        "payload_bytes_per_run": BENCHMARK_PAYLOAD_BYTES,
        "samples_ms": samples.iter().map(|sample| sample.as_secs_f64() * 1000.0).collect::<Vec<f64>>(),
        "median_ms": median.as_secs_f64() * 1000.0,
        "p90_ms": p90.as_secs_f64() * 1000.0,
        "avg_ms": avg_secs * 1000.0,
        "throughput_mib_per_sec": throughput_mib_per_sec,
        "ns_per_mb": ns_per_mb,
    });
    std::fs::write(
        &output_path,
        serde_json::to_string_pretty(&summary)
            .context("failed to encode integration benchmark summary as JSON")?,
    )
    .with_context(|| format!("failed to write benchmark summary to {}", output_path))?;

    eprintln!(
        "integration-benchmark shell non-interactive: sandbox_id={} app={} env={} runs={} median_ms={} p90_ms={} avg_ms={:.2} throughput_mib_per_sec={:.2} ns_per_mb={:.0} summary_json={}",
        sandbox_id,
        app_name,
        environment,
        BENCHMARK_RUNS,
        median.as_millis(),
        p90.as_millis(),
        avg_secs * 1000.0,
        throughput_mib_per_sec,
        ns_per_mb,
        output_path
    );

    assert!(
        median < Duration::from_secs(60),
        "integration benchmark median run time is too high: {:?}",
        median
    );

    Ok(())
}

async fn run_benchmark_iteration(
    client: &mut ModalClient,
    app: &App,
    sandbox_id: &str,
) -> anyhow::Result<Duration> {
    let started_at = Instant::now();
    let run_future = run_shell(
        client,
        app,
        ShellRequest {
            sandbox_id: sandbox_id.to_string(),
            command: vec![
                "/bin/bash".to_string(),
                "-lc".to_string(),
                BENCHMARK_SCRIPT.to_string(),
            ],
            cmd_provided: true,
            pty: false,
            task_wait_timeout_secs: DEFAULT_TASK_WAIT_TIMEOUT_SECS,
        },
    );
    tokio::time::timeout(RUN_TIMEOUT, run_future)
        .await
        .context("integration benchmark iteration timed out")??;
    Ok(started_at.elapsed())
}
