# Vodk NextGen

**Version 2.39.0 | Windows x64 | NVIDIA RTX | Experimental**

Vodk NextGen is an independent fork of VODKA 0.5.2 by skuza and contributors, based on the LARP Xbox Series compatibility layer.

Developed by **Nasty**, NextGen focuses on memory management, usability and a dedicated portable launcher.

## Features

- Dedicated NextGen launcher and visual identity.
- Portable Engine directory detection.
- Independent configuration and settings.
- Per-session logs and configuration snapshots.
- Protection against upstream updates overwriting NextGen.
- Experimental adaptive VRAM cache management.
- Original runtime manager and graphics controls.

## NextGen 2.39 Memory Optimization

- Adaptive inactive mip cache limit.
- Reduced cache limit to 64 MiB near the VRAM budget target.
- Normal cache limit restored at 512 MiB of headroom.
- Explicit user overrides remain supported.
- No texture resolution changes.

Performance improvements are not guaranteed and may vary depending on hardware and workload.

## System Requirements

- Windows 10 or 11 (64-bit).
- NVIDIA GeForce RTX graphics card.
- AVX2-compatible processor.
- DirectX 12 compatible drivers.
- Microsoft Edge WebView2.
- A legally obtained compatible game copy.

## Installation

1. Download the portable release when available.
2. Extract the archive into a writable folder.
3. Launch Vodk NextGen.exe.
4. Select your game directory.
5. Configure the required runtimes and graphics settings.
6. Launch the game.

## Project Status

NextGen is experimental and is not an official PC port.

Some inherited features and runtime integrations may require further testing. INT8 Frame Generation integration and automated benchmarks are not yet validated in this launcher.

## Credits

- **Nasty** - Vodk NextGen development.
- **skuza** - Original VODKA project.
- **LARP contributors** - Compatibility layer and upstream development.
- **worldsmithh** - WorldSmith.
- **Cavs** - WorldSmith artwork.

Additional credits and upstream documentation are available in
[docs/VODKA-UPSTREAM.md](docs/VODKA-UPSTREAM.md).

Original project:
https://github.com/skuza-oss/vodka

## License

GNU General Public License v3 or later.

See [LICENSE](LICENSE) for details.
Third-party components retain their respective licenses.

## Disclaimer

This project is independent and is not affiliated with or endorsed by the original game developer or publisher.

Game files are not provided.

## Source availability and build requirements

This repository contains the NextGen source code and launcher.

The shader replacement sources and third-party runtime binaries
are not included pending redistribution rights verification.

A complete engine build requires these additional components.
The standalone launcher can be built separately.

DLSS INT8 and MFG Unlocker remain supported features of the
local complete edition, but their binaries are not included
in this repository.

