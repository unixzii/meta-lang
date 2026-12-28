# Compiler storage benchmarks

This is a local snapshot of the storage refactor on arm64 macOS with Rust
1.98.0. The baseline is the compiler at `683792b`, which adds the benchmark
without changing compiler behavior. These synthetic projects stress repeated
names, scopes, nested generic values and inlining. Real projects can have
different distributions of identifiers, declarations and exported APIs.

## Results

| Workload | Target | Before (ms) | After (ms) | Time saved | Before (allocations) | After (allocations) | Before (MiB) | After (MiB) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Control flow | JS | 67.96 | 33.89 | 50.1% | 1,535,882 | 315,438 | 90.61 | 27.83 |
| Control flow | Swift | 72.45 | 39.51 | 45.5% | 1,735,884 | 415,445 | 92.81 | 27.83 |
| Generics and inline | JS | 113.19 | 62.62 | 44.7% | 3,036,126 | 705,709 | 102.26 | 28.31 |
| Generics and inline | Swift | 143.02 | 67.46 | 52.8% | 3,996,163 | 695,756 | 105.47 | 30.91 |

The last two columns measure peak live requested heap bytes per compilation.
The median maximum resident set size of the entire four-case benchmark
process went from 213.41 to 115.86 MiB (45.7% lower).

| Rust layout in bytes | Before | After |
| --- | ---: | ---: |
| Span | 24 | 12 |
| Syntax identifier | 48 | 16 |
| Syntax expression | 88 | 40 |
| Syntax statement | 248 | 56 |
| Type stored in an expression | 48 | 4 |
| IR expression | 176 | 56 |
| IR statement | 352 | 80 |

Layout sizes exclude backing storage and are specific to this build.

## Method

- Run `cargo xtask bench` at both revisions. The driver loads 100 imports
  with 10,000 functions per workload. Each case warms up once and reports
  the median of nine complete compilations including output destruction.
  Fixture creation, writing output files and host compilation are excluded.
- Alternate the two benchmark executables five times. Report the median of
  the five medians, keeping all runs. One optimized control-flow JS run took
  75.44 ms, compared with 32.99–34.45 ms for the other four runs.
  All four output fingerprints matched the baseline in every run.
- Measure the benchmark executables directly with macOS `/usr/bin/time -l`
  for process RSS. Measuring Cargo would include compiler build processes.
- Collect heap figures separately with an external Rust counting allocator
  delegating to System. After warm-up, count successful allocations and
  reallocations and track the maximum of requested live bytes while calling
  `metac::compile` and dropping its outputs. Reallocation replaces the old
  request with the new size. These figures exclude allocator overhead and
  retained pages. The probe is external to keep unsafe allocator hooks out
  of the workspace. The normal benchmark reports timings, sizes and output
  fingerprints without allocation instrumentation.
