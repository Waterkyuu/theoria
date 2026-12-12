//! Compare cold release builds of two Theoria checkouts on the same runner.
use std::{
    env,
    error::Error,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Clone, Copy)]
struct Metrics {
    /// Time spent in cargo build, excluding dependency downloads.
    elapsed: Duration,
    /// Size of the release executable without installers.
    bytes: u64,
}

fn compare(before: Metrics, after: Metrics) -> (String, bool) {
    let time_failed = after.elapsed.as_nanos() * 100 > before.elapsed.as_nanos() * 130;
    let size_failed = u128::from(after.bytes) * 100 > u128::from(before.bytes) * 110;
    let result = |failed| if failed { "FAIL" } else { "PASS" };
    let table = format!(
        "| Metric | Baseline | Current | Maximum | Result |\n\
         | --- | ---: | ---: | ---: | --- |\n\
         | Build time (s) | {:.3} | {:.3} | {:.3} (+30%) | {} |\n\
         | Executable (bytes) | {} | {} | {:.3} (+10%) | {} |",
        before.elapsed.as_secs_f64(),
        after.elapsed.as_secs_f64(),
        before.elapsed.as_secs_f64() * 1.3,
        result(time_failed),
        before.bytes,
        after.bytes,
        before.bytes as f64 * 1.1,
        result(size_failed),
    );
    (table, time_failed || size_failed)
}

fn revision(root: &Path) -> Result<String> {
    let output = Command::new("git")
        .current_dir(root)
        .args(["rev-parse", "HEAD"])
        .output()?;
    if !output.status.success() {
        return Err("Could not read the Git revision".into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

fn measure(root: &Path, target: &Path) -> Result<Metrics> {
    let cargo = |args: &[&str]| -> Result<()> {
        let result = Command::new("cargo")
            .current_dir(root)
            .env("CARGO_TARGET_DIR", target)
            .args(args)
            .status()?;
        if !result.success() {
            return Err(format!("cargo {} failed ({result})", args[0]).into());
        }
        Ok(())
    };
    cargo(&["fetch", "--locked"])?;
    let start = Instant::now();
    cargo(&[
        "build",
        "--locked",
        "--release",
        "--all-features",
        "--bin",
        "Theoria",
    ])?;
    let elapsed = start.elapsed();
    let bytes = fs::metadata(
        target
            .join("release")
            .join(format!("Theoria{}", env::consts::EXE_SUFFIX)),
    )?
    .len();
    Ok(Metrics { elapsed, bytes })
}

fn publish(report: &str) -> Result<()> {
    println!("{report}");
    if let Some(path) = env::var_os("GITHUB_STEP_SUMMARY") {
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        writeln!(file, "{report}")?;
    }
    Ok(())
}

fn main() -> Result<ExitCode> {
    let paths = env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let [baseline, current] = paths.as_slice() else {
        return Err("Usage: benchmark <baseline> <current>".into());
    };
    let baseline = baseline.canonicalize()?;
    let current = current.canonicalize()?;
    let title = format!(
        "### Rust build benchmark\n\nBaseline `{}`  \nCurrent `{}`\n",
        revision(&baseline)?,
        revision(&current)?
    );
    if !current.join("Cargo.toml").try_exists()? {
        return Err("The current revision must contain a root Cargo.toml".into());
    }
    if !baseline.join("Cargo.toml").try_exists()? {
        publish(&format!(
            "{title}\nSkipped comparison because the baseline predates the root Cargo.toml."
        ))?;
        return Ok(ExitCode::SUCCESS);
    }

    let scratch = env::temp_dir().join(format!("theoria-benchmark-{}", std::process::id()));
    fs::create_dir(&scratch)?;
    let measurements = measure(&baseline, &scratch.join("baseline")).and_then(|before| {
        measure(&current, &scratch.join("current")).map(|after| compare(before, after))
    });
    fs::remove_dir_all(&scratch)?;
    let (table, failed) = measurements?;
    publish(&format!("{title}\n{table}\n\nOne cold release build per revision on the same runner, with separate empty target directories. Build times exclude dependency downloads. Executable sizes exclude installers."))?;
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASELINE: Metrics = Metrics {
        elapsed: Duration::from_secs(10),
        bytes: 1000,
    };

    #[test]
    fn both_limits_are_inclusive() {
        let (report, failed) = compare(
            BASELINE,
            Metrics {
                elapsed: Duration::from_secs(13),
                bytes: 1100,
            },
        );
        assert!(!failed);
        assert_eq!(report.matches("PASS").count(), 2);
    }

    #[test]
    fn one_nanosecond_above_time_limit_fails_before_display_rounding() {
        let (report, failed) = compare(
            BASELINE,
            Metrics {
                elapsed: Duration::new(13, 1),
                bytes: 900,
            },
        );
        assert!(failed);
        assert!(report
            .lines()
            .any(|row| row.contains("Build time") && row.contains("FAIL")));
    }

    #[test]
    fn faster_build_cannot_offset_executable_growth() {
        let (report, failed) = compare(
            BASELINE,
            Metrics {
                elapsed: Duration::from_secs(9),
                bytes: 1101,
            },
        );
        assert!(failed);
        assert!(report
            .lines()
            .any(|row| row.contains("Executable") && row.contains("FAIL")));
    }
}
