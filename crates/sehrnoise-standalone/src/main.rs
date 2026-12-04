//! The standalone application.
//!
//! The application is the plugin without a host: the same engine, the same
//! parameters and the same panel, wrapped in a window of their own.
//!
//! The panel itself is the one in `sehrnoise-plugin`, so the two cannot
//! drift apart.

use cpal::traits::{DeviceTrait, HostTrait};
use nice_plug::prelude::*;
use sehrnoise_plugin::settings::{self, arg_value, has_arg};
use sehrnoise_plugin::SehrNoise;

/// nice-plug's default period size. Some devices only accept larger buffers,
/// so the backend is queried before starting and the value is adjusted.
const DEFAULT_PERIOD_SIZE: u32 = 512;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let store = settings::SettingsStore::load();
    // Explicit command-line values win; saved ones fill in what is missing.
    let mut args = settings::merge_args(&args, store.settings());

    if needs_period_probe(&args) {
        if let Some(period_size) = supported_period_size(&args) {
            args.push("--period-size".to_owned());
            args.push(period_size.to_string());
        }
    }

    // Tell the shared editor this process is the standalone application, so
    // the Settings button appears (T8.4b) even if the binary was renamed.
    std::env::set_var("SEHRNOISE_STANDALONE", "1");
    nice_export_standalone_with_args::<SehrNoise, _>(args);
}

/// Whether to ask the device what period it supports.
///
/// An explicit period — from the command line or the saved settings — is
/// taken as the user's choice and is not second-guessed.
fn needs_period_probe(args: &[String]) -> bool {
    wants_audio(args) && !has_arg(args, "-p", "--period-size")
}

/// Whether the user asked for something that doesn't start an audio stream.
fn wants_audio(args: &[String]) -> bool {
    if args
        .iter()
        .any(|arg| matches!(arg.as_str(), "-h" | "--help" | "-V" | "--version"))
    {
        return false;
    }

    !matches!(
        arg_value(args, "-b", "--backend").as_deref(),
        Some("jack" | "dummy")
    )
}

/// Picks a period size the output device supports.
///
/// Returns `None` when the default is already supported or when the device
/// cannot be inspected, in which case nice-plug keeps its own default.
fn supported_period_size(args: &[String]) -> Option<u32> {
    let sample_rate = arg_value(args, "-r", "--sample-rate")
        .and_then(|rate| rate.parse().ok())
        .unwrap_or(48_000);

    let debug = std::env::var_os("SEHRNOISE_DEBUG_PERIOD").is_some();
    let host = match cpal::host_from_id(cpal_host_id()?) {
        Ok(host) => host,
        Err(err) => {
            if debug {
                eprintln!("host unavailable: {err:?}");
            }
            return None;
        }
    };
    let device = match arg_value(args, "--output-device", "--output-device") {
        // `--output-device` has no short form; both parameters are the long one.
        Some(name) => host.output_devices().ok()?.find(|device| {
            device
                .description()
                .is_ok_and(|description| description.name() == name)
        })?,
        None => match host.default_output_device() {
            Some(device) => device,
            None => {
                if debug {
                    eprintln!("no default output device");
                }
                return None;
            }
        },
    };

    let mut candidates = Vec::new();
    let configs = match device.supported_output_configs() {
        Ok(configs) => configs,
        Err(err) => {
            if debug {
                eprintln!("cannot query output configs: {err:?}");
            }
            return None;
        }
    };
    for config in configs {
        if std::env::var_os("SEHRNOISE_DEBUG_PERIOD").is_some() {
            eprintln!(
                "config: {} Hz..={} Hz, buffer {:?}",
                config.min_sample_rate(),
                config.max_sample_rate(),
                config.buffer_size()
            );
        }
        let (min, max) = match config.buffer_size() {
            cpal::SupportedBufferSize::Range { min, max } => (*min, *max),
            cpal::SupportedBufferSize::Unknown => continue,
        };
        if !(config.min_sample_rate()..=config.max_sample_rate()).contains(&sample_rate) {
            continue;
        }
        if (min..=max).contains(&DEFAULT_PERIOD_SIZE) {
            return None;
        }
        candidates.push(DEFAULT_PERIOD_SIZE.clamp(min, max));
    }

    candidates
        .iter()
        .copied()
        .filter(|size| *size > DEFAULT_PERIOD_SIZE)
        .min()
        .or_else(|| candidates.into_iter().max())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn cpal_host_id() -> Option<cpal::HostId> {
    Some(cpal::HostId::Alsa)
}

#[cfg(target_os = "macos")]
fn cpal_host_id() -> Option<cpal::HostId> {
    Some(cpal::HostId::CoreAudio)
}

#[cfg(target_os = "windows")]
fn cpal_host_id() -> Option<cpal::HostId> {
    Some(cpal::HostId::Wasapi)
}

#[cfg(not(any(
    all(unix, not(target_os = "macos")),
    target_os = "macos",
    target_os = "windows"
)))]
fn cpal_host_id() -> Option<cpal::HostId> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use sehrnoise_plugin::settings::{Backend, Settings};

    fn launch_args(settings: &Settings) -> Vec<String> {
        settings::merge_args(&["sehrnoise".to_string()], settings)
    }

    #[test]
    fn no_saved_settings_keep_the_period_probe() {
        assert!(needs_period_probe(&launch_args(&Settings::default())));
    }

    #[test]
    fn a_saved_period_skips_the_period_probe() {
        let settings = Settings {
            period_size: Some(1024),
            ..Settings::default()
        };
        assert!(!needs_period_probe(&launch_args(&settings)));
    }

    #[test]
    fn a_saved_jack_or_dummy_backend_skips_the_period_probe() {
        for backend in [Backend::Jack, Backend::Dummy] {
            let settings = Settings {
                backend: Some(backend),
                ..Settings::default()
            };
            assert!(
                !needs_period_probe(&launch_args(&settings)),
                "{backend:?} would ignore the period anyway"
            );
        }
    }

    #[test]
    fn a_cli_period_skips_the_period_probe() {
        let args = vec!["sehrnoise".to_string(), "-p".to_string(), "256".to_string()];
        assert!(!needs_period_probe(&args));
    }
}
