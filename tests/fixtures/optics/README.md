# Optical regression baseline

`stochastic_m3_1_4.wgsl` is the unmodified GemCraft runtime shader from feedback build 0.3.0-m3.1.4, copied before the M3.1.5 integrator change. The opt-in hardware test runs it with identical cube/material/light inputs to measure flat-facet grain against deterministic weighted tracing. This is our own previous implementation, not source-app code. It is test-only; the portable package uses only the current embedded production shader.
