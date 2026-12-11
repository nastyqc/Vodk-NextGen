# Vodk NextGen 3.0.0 RC1

## Intelligent Engine Update

This release candidate introduces a substantial update
to the engine architecture and performance tooling.

### Engine

- Dedicated NextGen Core module.
- Adaptive memory management policies.
- Persistent pipeline learning across sessions.
- Historical pipeline ranking and predictive ordering.
- CPU and RAM-aware pipeline worker scheduling.
- Improved pipeline cache diagnostics.
- Adaptive heap and residency management.
- Optimized storage destination indexing.
- Adaptive Zstandard storage caching.
- Experimental native DirectStorage and GDeflate support.
- Foundations for adaptive frame pacing.

### Launcher and tools

- Integrated automatic ten-scene benchmark.
- Performance and memory telemetry.
- CSV, JSON and HTML benchmark reports.
- Additional development and diagnostic tools.

### Known limitations

- This version is a release candidate.
- Overall FPS improvements are not established.
- Native GPU caching and GDeflate remain experimental.
- These experimental features are disabled in the
  recommended runtime profile.
- Adaptive frame pacing requires further validation.
- DLSS INT8 shutdown stability remains under investigation.
- Benchmark automation requires further stability testing.

### Attribution

Vodk NextGen is an independent fork based on VODKA 0.5.2.

NextGen development and maintenance: Nasty.

Original upstream authors, contributors, copyright notices
and licenses are preserved.

See AUTHORS.md, LICENSE and docs/VODKA-UPSTREAM.md.