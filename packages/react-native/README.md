# react-native-blerivo

React Native turbo module for the Blerivo Rust core. The TypeScript and C++ bindings and the turbo-module glue come
from [uniffi-bindgen-react-native](https://github.com/jhugman/uniffi-bindgen-react-native) over `blerivo-ffi`.

## Install

```bash
npm install react-native-blerivo@dev
```

## Web

In the browser the package runs the same Rust core as WebAssembly. Load it once before the first call:

```ts
import { uniffiInitAsync, identify } from 'react-native-blerivo';

await uniffiInitAsync();
```

Vite and webpack 5 resolve the module on their own. Under Metro (Expo Web, React Native Web), add `wasm` to
`resolver.assetExts` and pass the asset's URI to `uniffiInitAsync`.

## Regenerating the bindings

```bash
pnpm run generate
```

## Building the native libraries

The Rust library ships prebuilt inside the package. iOS needs Xcode and the iOS Rust targets; Android needs the NDK;
the web build needs `wasm-bindgen`, as [CONTRIBUTING.md](../../CONTRIBUTING.md) describes.

```bash
pnpm exec ubrn build ios --config ubrn.config.yaml --release
./rename-core-library.sh
pnpm exec ubrn build android --config ubrn.config.yaml --release
pnpm exec ubrn build wasm2 --config ubrn.config.yaml --release
```
