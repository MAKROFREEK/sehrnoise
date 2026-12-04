//! Persisted launch settings (T8.4a/b).
//!
//! The settings file records the audio-output choices that nice-plug otherwise
//! only accepts as command-line arguments. It lives beside the user presets
//! and is versioned. The standalone reads it at startup and shows the values
//! in a read-only modal; editing and saving come with T8.4c.

use std::path::PathBuf;

use serde::Deserialize;

/// The version of the settings file this build writes and reads.
const FORMAT_VERSION: u32 = 1;

/// The audio backend to ask nice-plug for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    Auto,
    Alsa,
    Jack,
    Dummy,
}

impl Backend {
    /// The spelling nice-plug's command line accepts.
    pub fn as_str(self) -> &'static str {
        match self {
            Backend::Auto => "auto",
            Backend::Alsa => "alsa",
            Backend::Jack => "jack",
            Backend::Dummy => "dummy",
        }
    }

    /// The backend a command-line value names.
    fn from_cli(text: &str) -> Option<Self> {
        match text {
            "auto" => Some(Backend::Auto),
            "alsa" => Some(Backend::Alsa),
            "jack" => Some(Backend::Jack),
            "dummy" => Some(Backend::Dummy),
            _ => None,
        }
    }

    /// Whether nice-plug offers this backend on the running platform. ALSA is
    /// the Linux one; a settings file synced from Linux must not block a
    /// launch on macOS or Windows.
    fn is_supported_here(self) -> bool {
        match self {
            Backend::Auto | Backend::Jack | Backend::Dummy => true,
            Backend::Alsa => cfg!(all(unix, not(target_os = "macos"))),
        }
    }
}

/// The audio-output choices saved between runs.
///
/// Every field is optional: `None` means "use nice-plug's own default", which
/// is what keeps a missing field distinct from an explicitly saved value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub backend: Option<Backend>,
    pub output_device: Option<String>,
    pub sample_rate: Option<f32>,
    pub period_size: Option<u32>,
}

/// Which settings the command line set for this run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LaunchOverrides {
    pub backend: bool,
    pub output_device: bool,
    pub sample_rate: bool,
    pub period_size: bool,
}

/// Mark the settings present on the command line, which win over saved ones.
pub fn launch_overrides(args: &[String]) -> LaunchOverrides {
    LaunchOverrides {
        backend: has_arg(args, "-b", "--backend"),
        output_device: has_arg(args, "--output-device", "--output-device"),
        sample_rate: has_arg(args, "-r", "--sample-rate"),
        period_size: has_arg(args, "-p", "--period-size"),
    }
}

/// What the Settings modal shows: the values in force, with the defaults
/// nice-plug would use when a field was never saved.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsView {
    settings: Settings,
    overrides: LaunchOverrides,
}

impl SettingsView {
    /// The view for this run: saved values, with the command line's values
    /// laid over them and marked as overridden.
    pub fn from_launch(settings: &Settings, args: &[String]) -> Self {
        let overrides = launch_overrides(args);
        let mut effective = settings.clone();

        if overrides.backend {
            effective.backend = arg_value(args, "-b", "--backend")
                .as_deref()
                .and_then(Backend::from_cli);
        } else {
            // Mirror the launch route: `merge_args` drops a saved backend
            // this platform lacks, so the modal must show Auto too.
            effective.backend = settings
                .backend
                .filter(|backend| backend.is_supported_here());
        }
        if overrides.output_device {
            effective.output_device = arg_value(args, "--output-device", "--output-device")
                .filter(|text| !text.trim().is_empty());
        }
        if overrides.sample_rate {
            effective.sample_rate =
                arg_value(args, "-r", "--sample-rate").and_then(|text| text.parse().ok());
        }
        if overrides.period_size {
            effective.period_size =
                arg_value(args, "-p", "--period-size").and_then(|text| text.parse().ok());
        }

        Self {
            settings: effective,
            overrides,
        }
    }

    pub fn backend(&self) -> Backend {
        self.settings.backend.unwrap_or(Backend::Auto)
    }

    pub fn output_device(&self) -> Option<&str> {
        self.settings.output_device.as_deref()
    }

    pub fn sample_rate(&self) -> f32 {
        self.settings.sample_rate.unwrap_or(48_000.0)
    }

    /// `None` means automatic: the launcher probes the device.
    pub fn period_size(&self) -> Option<u32> {
        self.settings.period_size
    }

    pub fn overrides(&self) -> LaunchOverrides {
        self.overrides
    }
}

/// The Settings modal's user-interface state: whether there is anything to
/// show, and whether the modal is open.
pub struct SettingsPanel {
    view: Option<SettingsView>,
    open: bool,
}

impl SettingsPanel {
    pub fn new(view: Option<SettingsView>) -> Self {
        Self { view, open: false }
    }

    pub fn view(&self) -> Option<&SettingsView> {
        self.view.as_ref()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
    }
}

/// The file's shape: a version, so a future format can be recognised, and
/// the same optional fields as [`Settings`]. Strict about unknown keys, so a
/// misspelled setting is reported instead of silently launching defaults.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsFile {
    version: u32,
    #[serde(default)]
    backend: Option<Backend>,
    #[serde(default)]
    output_device: Option<String>,
    #[serde(default)]
    sample_rate: Option<f32>,
    #[serde(default)]
    period_size: Option<u32>,
}

/// The settings file, read at startup.
pub struct SettingsStore {
    settings: Settings,
}

impl SettingsStore {
    /// Read the settings from the default location.
    pub fn load() -> Self {
        match default_path() {
            Some(path) => Self::at(path),
            None => Self {
                settings: Settings::default(),
            },
        }
    }

    /// Read the settings from one explicit path (tests use this too).
    pub fn at(path: PathBuf) -> Self {
        Self {
            settings: read(&path),
        }
    }

    /// The settings the rest of the application should use.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }
}

/// Finds the value of a `-s value`, `--long value` or `--long=value` option.
pub fn arg_value(args: &[String], short: &str, long: &str) -> Option<String> {
    let mut args = args.iter().skip(1);
    while let Some(arg) = args.next() {
        if arg == short || arg == long {
            return args.next().cloned();
        }
        if let Some(value) = arg.strip_prefix(&format!("{long}=")) {
            return Some(value.to_owned());
        }
        if let Some(value) = arg.strip_prefix(short).filter(|v| !v.is_empty()) {
            return Some(value.trim_start_matches('=').to_owned());
        }
    }

    None
}

/// Whether the command line carries one option, with a value.
pub fn has_arg(args: &[String], short: &str, long: &str) -> bool {
    arg_value(args, short, long).is_some()
}

/// Add the saved values that the command line did not explicitly set.
///
/// The launcher parses its own arguments with nice-plug's defaults filled in,
/// so "was this flag given?" cannot be answered after parsing: it is answered
/// here, before the launcher sees the list.
pub fn merge_args(cli: &[String], settings: &Settings) -> Vec<String> {
    let mut args = cli.to_vec();

    let backend = settings.backend.and_then(|backend| {
        if backend.is_supported_here() {
            Some(backend.as_str().to_string())
        } else {
            eprintln!(
                "sehrnoise: saved backend {} is not available on this platform; using Auto",
                backend.as_str()
            );
            None
        }
    });
    fill_in(&mut args, cli, "-b", "--backend", backend);
    fill_in(
        &mut args,
        cli,
        "--output-device",
        "--output-device",
        settings.output_device.clone(),
    );
    fill_in(
        &mut args,
        cli,
        "-r",
        "--sample-rate",
        settings.sample_rate.map(|rate| rate.to_string()),
    );
    fill_in(
        &mut args,
        cli,
        "-p",
        "--period-size",
        settings.period_size.map(|period| period.to_string()),
    );

    args
}

/// Append one saved option unless the command line already set it.
fn fill_in(args: &mut Vec<String>, cli: &[String], short: &str, long: &str, value: Option<String>) {
    if has_arg(cli, short, long) {
        return;
    }
    if let Some(value) = value {
        args.push(long.to_string());
        args.push(value);
    }
}

/// Read the file. A missing file is a fresh start; anything unreadable or
/// invalid is preserved as `settings.json.bak` before defaults are used.
fn read(path: &std::path::Path) -> Settings {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Settings::default(),
        Err(e) => {
            eprintln!(
                "sehrnoise: cannot read {}: {e}; \
                 keeping a copy as {}.bak",
                path.display(),
                path.display()
            );
            let _ = std::fs::copy(path, path.with_extension("json.bak"));
            return Settings::default();
        }
    };
    match parse(&text) {
        Ok(settings) => settings,
        Err(e) => {
            eprintln!(
                "sehrnoise: {} is not a usable settings file ({e}); \
                 keeping a copy as {}.bak",
                path.display(),
                path.display()
            );
            let _ = std::fs::copy(path, path.with_extension("json.bak"));
            Settings::default()
        }
    }
}

/// Parse and validate the file's text.
fn parse(text: &str) -> Result<Settings, String> {
    let file: SettingsFile =
        serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
    if file.version != FORMAT_VERSION {
        return Err(format!(
            "the file says version {}, this build reads version {FORMAT_VERSION}",
            file.version
        ));
    }

    let mut settings = Settings {
        backend: file.backend,
        output_device: file.output_device,
        sample_rate: file.sample_rate,
        period_size: file.period_size,
    };
    if let Some(rate) = settings.sample_rate {
        if !rate.is_finite() || rate <= 0.0 {
            return Err(format!("sample rate {rate} is not a positive number"));
        }
    }
    if let Some(period) = settings.period_size {
        if period == 0 {
            return Err("period size must be at least one frame".to_string());
        }
    }
    if let Some(device) = &mut settings.output_device {
        let trimmed = device.trim();
        if trimmed.is_empty() {
            settings.output_device = None;
        } else if trimmed.len() != device.len() {
            *device = trimmed.to_string();
        }
    }
    Ok(settings)
}

/// The settings file inside a configuration directory, beside the user
/// presets.
pub fn settings_path_in(config_dir: PathBuf) -> PathBuf {
    config_dir.join("sehrnoise").join("settings.json")
}

/// Where settings live, from the environment.
pub fn default_path() -> Option<PathBuf> {
    Some(settings_path_in(crate::userpresets::default_config_dir()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unique scratch file, so parallel tests never share one.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("sehrnoise-settings-tests")
            .join(format!("{}-{}", std::process::id(), name));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("settings.json")
    }

    #[test]
    fn a_saved_file_round_trips() {
        let path = scratch("roundtrip");
        std::fs::write(
            &path,
            r#"{
                "version": 1,
                "backend": "alsa",
                "output_device": "default",
                "sample_rate": 44100,
                "period_size": 1024
            }"#,
        )
        .unwrap();

        let store = SettingsStore::at(path);
        let settings = store.settings();
        assert_eq!(settings.backend, Some(Backend::Alsa));
        assert_eq!(settings.output_device.as_deref(), Some("default"));
        assert_eq!(settings.sample_rate, Some(44_100.0));
        assert_eq!(settings.period_size, Some(1024));
    }

    #[test]
    fn an_unreadable_file_is_preserved_as_a_bak_copy() {
        let path = scratch("corrupt");
        std::fs::write(&path, "{ not json").unwrap();
        let store = SettingsStore::at(path.clone());

        assert_eq!(store.settings(), &Settings::default());
        let bak = path.with_extension("json.bak");
        assert_eq!(
            std::fs::read_to_string(&bak).unwrap(),
            "{ not json",
            "the .bak copy lost the original bytes"
        );
    }

    #[test]
    fn invalid_numbers_are_refused() {
        for (name, body) in [
            ("zero-rate", r#"{ "version": 1, "sample_rate": 0 }"#),
            (
                "negative-rate",
                r#"{ "version": 1, "sample_rate": -44100 }"#,
            ),
            ("zero-period", r#"{ "version": 1, "period_size": 0 }"#),
        ] {
            let path = scratch(name);
            std::fs::write(&path, body).unwrap();
            let store = SettingsStore::at(path.clone());
            assert_eq!(
                store.settings(),
                &Settings::default(),
                "{name} was accepted"
            );
            assert!(
                path.with_extension("json.bak").exists(),
                "{name} was not preserved"
            );
        }
    }

    #[test]
    fn a_misspelled_setting_is_refused() {
        let path = scratch("misspelled");
        std::fs::write(&path, r#"{ "version": 1, "sample-rate": 48000 }"#).unwrap();
        let store = SettingsStore::at(path.clone());

        assert_eq!(store.settings(), &Settings::default());
        assert!(path.with_extension("json.bak").exists());
    }

    #[test]
    fn a_blank_output_device_means_the_default_device() {
        let path = scratch("blank-device");
        std::fs::write(&path, r#"{ "version": 1, "output_device": "   " }"#).unwrap();

        let store = SettingsStore::at(path);
        assert_eq!(store.settings().output_device, None);
    }

    #[test]
    fn a_future_format_is_not_overwritten_by_this_one() {
        let path = scratch("future");
        std::fs::write(&path, r#"{ "version": 99, "backend": "jack" }"#).unwrap();
        let store = SettingsStore::at(path.clone());

        assert_eq!(store.settings(), &Settings::default());
        assert!(path.with_extension("json.bak").exists());
    }

    #[test]
    fn a_missing_file_starts_from_defaults() {
        let store = SettingsStore::at(scratch("missing"));
        assert_eq!(store.settings(), &Settings::default());
        assert_eq!(store.settings().backend, None);
    }

    fn all_settings() -> Settings {
        Settings {
            backend: Some(Backend::Jack),
            output_device: Some("hw:1".to_string()),
            sample_rate: Some(44_100.0),
            period_size: Some(1024),
        }
    }

    #[test]
    fn saved_values_fill_in_missing_cli_options() {
        let cli = vec!["sehrnoise".to_string()];
        assert_eq!(
            merge_args(&cli, &all_settings()),
            vec![
                "sehrnoise",
                "--backend",
                "jack",
                "--output-device",
                "hw:1",
                "--sample-rate",
                "44100",
                "--period-size",
                "1024",
            ]
        );
    }

    // ALSA exists only on Linux (not macOS). Elsewhere a synced file naming
    // it must not be injected, or clap would refuse to launch.
    #[test]
    #[cfg(all(unix, not(target_os = "macos")))]
    fn the_linux_backend_is_injected() {
        let settings = Settings {
            backend: Some(Backend::Alsa),
            ..Settings::default()
        };
        let merged = merge_args(&["sehrnoise".to_string()], &settings);
        assert_eq!(
            arg_value(&merged, "-b", "--backend").as_deref(),
            Some("alsa")
        );
    }

    #[test]
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn a_backend_this_platform_lacks_is_not_injected() {
        let settings = Settings {
            backend: Some(Backend::Alsa),
            ..Settings::default()
        };
        let merged = merge_args(&["sehrnoise".to_string()], &settings);
        assert!(!has_arg(&merged, "-b", "--backend"));
    }

    #[test]
    fn a_hand_written_file_becomes_the_launch_arguments() {
        let path = scratch("hand-written");
        std::fs::write(
            &path,
            r#"{
                "version": 1,
                "backend": "jack",
                "sample_rate": 48000,
                "period_size": 256
            }"#,
        )
        .unwrap();

        let store = SettingsStore::at(path);
        let merged = merge_args(&["sehrnoise".to_string()], store.settings());
        assert_eq!(
            merged,
            vec![
                "sehrnoise",
                "--backend",
                "jack",
                "--sample-rate",
                "48000",
                "--period-size",
                "256",
            ]
        );
    }

    #[test]
    fn cli_values_win_over_saved_ones() {
        let cli = vec![
            "sehrnoise".to_string(),
            "-b".to_string(),
            "jack".to_string(),
            "--output-device=hw:2".to_string(),
            "-r48000".to_string(),
            "-p256".to_string(),
        ];
        assert_eq!(merge_args(&cli, &all_settings()), cli);
    }

    #[test]
    fn a_saved_period_counts_as_explicit_but_an_absent_one_does_not() {
        let mut settings = all_settings();
        let merged = merge_args(&["sehrnoise".to_string()], &settings);
        assert!(has_arg(&merged, "-p", "--period-size"));

        settings.period_size = None;
        let merged = merge_args(&["sehrnoise".to_string()], &settings);
        assert!(!has_arg(&merged, "-p", "--period-size"));
    }

    #[test]
    fn no_saved_settings_leave_the_arguments_alone() {
        let cli = vec!["sehrnoise".to_string(), "--help".to_string()];
        assert_eq!(merge_args(&cli, &Settings::default()), cli);
    }

    #[test]
    fn launch_overrides_mark_only_the_cli_fields() {
        let args: Vec<String> = [
            "sehrnoise",
            "--backend=jack",
            "--output-device",
            "hw:1",
            "-r",
            "44100",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        let overrides = launch_overrides(&args);
        assert!(overrides.backend);
        assert!(overrides.output_device);
        assert!(overrides.sample_rate);
        assert!(!overrides.period_size);

        let args: Vec<String> = ["sehrnoise", "-p", "256"]
            .into_iter()
            .map(str::to_string)
            .collect();
        let overrides = launch_overrides(&args);
        assert!(overrides.period_size);
        assert!(!overrides.backend);
        assert!(!overrides.output_device);
        assert!(!overrides.sample_rate);
    }

    #[test]
    fn a_cli_value_wins_in_the_view_and_is_marked() {
        let args: Vec<String> = [
            "sehrnoise",
            "-b",
            "alsa",
            "--output-device=hw:2",
            "-r",
            "96000",
            "-p",
            "256",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        let view = SettingsView::from_launch(&all_settings(), &args);

        // The saved values are replaced by the CLI ones, so the modal shows
        // what this run actually uses.
        assert_eq!(view.backend(), Backend::Alsa);
        assert_eq!(view.output_device(), Some("hw:2"));
        assert_eq!(view.sample_rate(), 96_000.0);
        assert_eq!(view.period_size(), Some(256));

        let overrides = view.overrides();
        assert!(overrides.backend);
        assert!(overrides.output_device);
        assert!(overrides.sample_rate);
        assert!(overrides.period_size);
    }

    #[test]
    fn a_saved_backend_this_platform_lacks_shows_auto() {
        let settings = Settings {
            backend: Some(Backend::Alsa),
            ..Settings::default()
        };
        let view = SettingsView::from_launch(&settings, &[]);
        if cfg!(all(unix, not(target_os = "macos"))) {
            assert_eq!(view.backend(), Backend::Alsa);
        } else {
            assert_eq!(view.backend(), Backend::Auto);
        }
    }

    #[test]
    fn the_default_view_shows_auto_and_nice_plugs_defaults() {
        let view = SettingsView::from_launch(&Settings::default(), &[]);
        assert_eq!(view.backend(), Backend::Auto);
        assert_eq!(view.output_device(), None);
        assert_eq!(view.sample_rate(), 48_000.0);
        assert_eq!(view.period_size(), None);
    }

    #[test]
    fn a_saved_view_shows_the_saved_values() {
        let view = SettingsView::from_launch(&all_settings(), &[]);
        assert_eq!(view.backend(), Backend::Jack);
        assert_eq!(view.output_device(), Some("hw:1"));
        assert_eq!(view.sample_rate(), 44_100.0);
        assert_eq!(view.period_size(), Some(1024));
    }

    #[test]
    fn settings_live_beside_user_presets() {
        let config_dir = PathBuf::from("/cfg");
        assert_eq!(
            settings_path_in(config_dir.clone()),
            PathBuf::from("/cfg/sehrnoise/settings.json")
        );
        assert_eq!(
            settings_path_in(config_dir.clone()).parent(),
            crate::userpresets::path_in(config_dir).parent()
        );
    }
}
