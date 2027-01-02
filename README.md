# Neon

A native Minecraft ghost client written in Rust.

The menu opens with **Right Shift** by default.

## Supported versions

| Minecraft | Vanilla | Forge | NeoForge | Fabric | Renderer |
| --- | :---: | :---: | :---: | :---: | --- |
| 1.7.10 | ✅ | ✅ | - | ✅ | OpenGL, or Vulkan with Astatine (Sapphire Client) |
| 1.8.9 | ✅ | ✅ | - | ✅ | OpenGL, or Vulkan with Polydium or Astatine (Sapphire Client) |
| 26.2 | ✅ | ✅ | ✅ | ✅ | OpenGL, Vulkan |
| 26.3 | ✅ | ✅ | ✅ | ✅ | OpenGL, Vulkan |
| 26.4, 26.4.1 | ✅ | ✅ | ✅ | ✅ | OpenGL, Vulkan |

The loader also recognises Lunar Client, Badlion Client and LabyMod when they run one of these versions.

| Platform | Architecture | Library |
| --- | --- | --- |
| Windows | x86_64 | `neon.dll` |
| Linux | x86_64 | `libneon.so` |

## Usage

1. Download `neon-loader-gui` for your platform from the latest release.
2. Start Minecraft, then start the loader.
3. Select the game and inject.

There is also a command line loader. Both arguments are optional:

```sh
neon-loader [library] [pid]
```

Without a process id it picks the most recently started game. On Linux the loader uses `ptrace` and asks for permission through `pkexec` if `kernel.yama.ptrace_scope` blocks it.

### Which library is loaded

1. The path given on the command line, if any.
2. `neon.dll` or `libneon.so` next to the loader.
3. The library from the latest GitHub release. It is verified against the SHA-256 checksum published by GitHub and cached in `%LOCALAPPDATA%\neon` or `~/.cache/neon`. The cached copy is reused until a newer release is published.

## Building

You need the latest stable Rust toolchain, plus the MSVC build tools on Windows or a C compiler on Linux.

```sh
cargo build --release --workspace
```

The library and both loaders are written to `target/release`. Since they end up next to each other, a loader you build yourself always uses the library you built with it.

Every push to `master` is built for Windows and Linux by GitHub Actions. Maintainers publish releases with `scripts/release.sh`, see `scripts/release.sh --help`.

## Architecture

```mermaid
flowchart TD
    loader["neon-loader, neon-loader-gui"] -->|injects| neon
    mapping["neon-mapping"] --- loader
    mapping --- neon

    neon["neon<br/>features, menu, HUD, config"] --> sdk["neon-sdk<br/>version independent game API"]
    neon --> ui["neon-ui<br/>immediate mode UI"]
    neon --> world["neon-world-render<br/>ESP, lines, highlights"]

    legacy["neon-sdk-legacy<br/>1.7.10, 1.8.9"] -->|implements| sdk
    modern["neon-sdk-v26<br/>26.2 to 26.4.1"] -->|implements| sdk
    sdk --> jvm["neon-jvm<br/>JNI and JVMTI hooks"]

    ui --> uirender["neon-ui-render"]
    uirender --> render["neon-render<br/>graphics abstraction"]
    world --> render
    opengl["neon-render-opengl"] -->|implements| render
    vulkan["neon-render-vulkan"] -->|implements| render
```

## Contributing

Contributions are welcome. Open an issue to report a bug or suggest a feature, or send a pull request.

## License

Neon is licensed under the [GNU Affero General Public License v3.0](LICENSE). The bundled fonts have their own licenses, found next to them in `crates/neon/assets/fonts`. Mapping data belongs to its respective authors.
