# tinyasr

Telegram's speech recognition, copied from
[dkaraush/tinyasr](https://github.com/dkaraush/tinyasr/tree/82df8aaa266baacd80f54f80459028dd24e55b31) under the
[Apache License 2.0](LICENSE). `src` is unchanged; `Cargo.toml` leaves out the
static library and the release profile.

The language packs are not here. DSH downloads the one it needs from
[TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR);
`crates/experimental/speech-to-text-tinyasr/src/packs.rs` lists them.

To update: replace `src` and `LICENSE`, then run the tests of
`dsh-experimental-speech-to-text-tinyasr`.
