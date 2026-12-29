# neko-tinyasr

Standalone offline speech-to-text utility, licensed under the [GNU GPL v3 or later](../../src/frontend/public/licenses/tinyasr-GPL-3.0.txt). See [credits](../../src/frontend/public/licenses/tinyasr-NOTICE.txt) and [Silero VAD license](../../src/frontend/public/licenses/silero-vad-MIT.txt).

Build with `cargo build --locked --release -p neko-tinyasr`. No WebShell service or network is required at runtime. The LPK builds this binary separately in [scripts/build-release.sh](../../scripts/build-release.sh).

Use a trusted uncompressed TinyASR model and its **expected raw** SHA-256 from the [pinned manifest](../../src/plugins/tinyasr/models.json). Omit the language to print the available codes, one per line. Pass a language to transcribe up to 60 seconds of mono signed 16-bit little-endian PCM sampled at 16 kHz. Output is UTF-8 text.

```sh
neko-tinyasr zh.tzf "$EXPECTED_SHA256"
neko-tinyasr zh.tzf "$EXPECTED_SHA256" zh-Hans < speech.s16le
```
