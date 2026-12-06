# blerivo (Flutter)

Flutter bindings for the Blerivo Rust core, generated with
[flutter_rust_bridge](https://github.com/fzyzcjy/flutter_rust_bridge) from `rust/src/api`, which mirrors the
`blerivo-ffi` surface. Android and iOS builds compile the Rust crate through Cargokit.

## Install

```bash
flutter pub add blerivo:0.1.0-dev.5
```

The app build compiles the Rust core, so install Rust through [rustup](https://rustup.rs) first.

## Regenerating the bindings

```bash
cargo install flutter_rust_bridge_codegen --version 2.13.0 --locked
flutter_rust_bridge_codegen generate
```

## Testing on the host

```bash
cargo build -p blerivo-flutter
BLERIVO_FLUTTER_LIBRARY=../../target/debug/libblerivo_flutter.dylib flutter test
```

Use `libblerivo_flutter.so` on Linux.
