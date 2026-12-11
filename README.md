# Vodk NextGen

**Version 3.0.0 RC1 | Windows x64 | Experimental**

## Intelligent Engine Update

Vodk NextGen is an independent fork of VODKA 0.5.2
by skuza and contributors, based on the LARP Xbox
Series compatibility layer.

Developed and maintained by **Nasty**.

NextGen focuses on adaptive memory management,
intelligent pipeline scheduling, storage optimization,
performance diagnostics and portable usability.

## What's new in 3.0

### NextGen Core

- Dedicated NextGen Core module.
- Adaptive memory management policies.
- Streaming and adaptive frame pacing foundations.
- Expanded performance diagnostics.

### Intelligent Pipeline Engine

- Persistent pipeline learning across sessions.
- Historical pipeline ranking.
- Predictive pipeline ordering.
- CPU and RAM-aware worker scheduling.
- Improved pipeline cache diagnostics.

### Memory and Storage

- Adaptive VRAM cache management.
- Adaptive heap allocation policies.
- Residency management.
- Storage destination indexing.
- Adaptive Zstandard storage caching.
- Experimental native DirectStorage and GDeflate.

### Launcher and Tools

- Dedicated NextGen portable launcher.
- Integrated WorldSmith benchmark automation.
- Ten-scene benchmark support.
- CPU, GPU, RAM and VRAM telemetry.
- HTML, CSV and JSON benchmark reports.
- Per-session logs and configuration snapshots.
- Additional development and diagnostic tools.

## Release Candidate Status

This is an experimental release candidate.

Overall FPS improvements have not yet been established.
Performance may vary depending on hardware, drivers,
game settings and pipeline cache state.

Native GPU caching, GDeflate and adaptive frame pacing
are disabled in the recommended runtime profile.

DLSS INT8 shutdown stability and benchmark automation
require further validation.

## System Requirements

- Windows 10 or 11, 64-bit.
- DirectX 12 compatible graphics hardware and drivers.
- NVIDIA RTX for supported DLSS features.
- AVX2-compatible processor.
- Microsoft Edge WebView2.
- A legally obtained compatible game copy.

## Installation

1. Download an available official NextGen release.
2. Extract it into a writable folder.
3. Start Vodk NextGen.exe.
4. Select your legally obtained game directory.
5. Configure required runtimes and graphics settings.
6. Launch the game.

The public package does not include personal saves,
learned pipeline history or personal game caches.

Benchmark automation requires compatible WorldSmith
installation and configured benchmark locations.

## Source availability and build requirements

The repository contains NextGen engine and launcher sources.

External shader replacement sources and third-party
runtime binaries remain subject to redistribution review.

A complete engine build may require additional components.

The standalone launcher can be built separately.

The experimental native DirectStorage probe requires
the DirectStorage 1.4 native SDK and the
NEXTGEN_DSTORAGE_SDK environment variable.

Native cache support is optional at compile time.

DLSS INT8 and MFG Unlocker external binaries are not
included in this repository.

## Release Notes

See [V3.0 RC1 Release Notes](docs/RELEASE-V3.0.0-RC1.md)
and [CHANGELOG](CHANGELOG.md).

## Credits

- **Nasty** - Vodk NextGen development and maintenance.
- **skuza** - Original VODKA project.
- **LARP contributors** - Compatibility layer and upstream development.
- **worldsmithh** - WorldSmith.
- **Cavs** - WorldSmith artwork.

See [AUTHORS.md](AUTHORS.md) and
[upstream documentation](docs/VODKA-UPSTREAM.md).

Original project:
https://github.com/skuza-oss/vodka

## License

GNU General Public License v3 or later.

See [LICENSE](LICENSE).

Third-party components retain their respective licenses.

## Disclaimer

This project is independent and is not affiliated with
or endorsed by the original game developer or publisher.

Game files are not provided.