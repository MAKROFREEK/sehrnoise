# sehrnoise

Simple noise generator. Eight sliders shape the sound. Runs on Linux, macOS, Windows.

## Download

Get the latest zip from [GitHub Releases](https://github.com/MAKROFREEK/sehrnoise/releases).
Unzip it. Keep the whole folder together.

## Run

- **Linux:** open `sehrnoise-standalone`.
- **macOS:** open `sehrnoise-standalone`. If macOS blocks it, right-click → Open.
- **Windows:** open `sehrnoise-standalone.exe`.

No install. No Rust needed.

**No sound on Linux?** Install PipeWire's JACK bridge, then restart the app:
`sudo pacman -S pipewire-jack` (Arch), `sudo apt install pipewire-jack` (Debian/Ubuntu).

## First sound

Noise starts quiet by default. If you hear little, raise **Master**. Make sure **Mute** is off.

## Controls

- **Preset** — pick a starting sound: White, Pink, Brown, Violet, Grey, Infra, Ultra, and more.
- **Eight sliders** — shape low to high bands, 31 Hz to 13 kHz. Up = more of that band.
- **Master** — overall volume.
- **Mute** — silence without closing.
- **Warp** — tilt the sound. `Default` is flat; `Slower` is darker.
- **Width** — `Mono`, `Normal`, or `Wide` stereo.
- **Randomize** — make a new curve.
- **Drift** — move the sliders slowly. Click again to stop.
- **Save** — store the current curve as a user preset.
- **Settings** — show the audio backend and output layout (standalone only).

## Presets

Choose a built-in preset from the dropdown. Click **Save** to keep your own curve.
User presets are stored in your config folder and appear in the same dropdown.

## More

- [LICENSE](LICENSE)
- [PROVENANCE.md](PROVENANCE.md) — where the algorithms came from
- [CLEAN_ROOM.md](CLEAN_ROOM.md) — how this was designed independently
