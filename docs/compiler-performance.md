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

## Type system refactor

The current benchmark uses the new data declarations and native bindings.
The following run used arm64 macOS, Rust 1.98.0 and the same 100-file,
10,000-function workload sizes. Each number is the median of nine timed
compilations after warm-up in one invocation of `cargo xtask bench`.
The historical column refers to the earlier storage refactor's final
compiler above. The language, generated representations and benchmark
sources have changed, so the comparison includes changes in compiler work.

| Workload | Target | Historical (ms) | Current (ms) | Current output fingerprint |
| --- | --- | ---: | ---: | --- |
| Control flow | JS | 33.89 | 68.97 | `c8d1bd11ff39eee5` |
| Control flow | Swift | 39.51 | 70.02 | `979b22518eb0d61c` |
| Generics and inline | JS | 62.62 | 90.46 | `906bfbd2270d0e39` |
| Generics and inline | Swift | 67.46 | 94.58 | `a6a27501c7a15f80` |
| Direct calls | JS | — | 84.26 | `4993ebff71d5ddfc` |
| Operator calls | JS | — | 92.64 | `4993ebff71d5ddfc` |
| Direct calls | Swift | — | 86.19 | `0b56feb6aa3c09ae` |
| Operator calls | Swift | — | 95.53 | `0b56feb6aa3c09ae` |

Compilation was slower in all four comparable cases. The benchmark asserts
equal output fingerprints for direct calls and operator syntax on each
backend. IR expressions grew from 56 to 64 bytes and statements from 80
to 88 bytes. Span, identifier, AST expression, AST statement and type IDs
remain 12, 16, 40, 56 and 4 bytes. The old heap and RSS measurements apply
only to the historical builds.

### Small modules

Compile each function separately with the default imports and again with
`--no-prelude`. Sizes below are uncompressed UTF-8 source bytes. The two
TypeScript declaration variants have equal sizes, shown per file.

| Body | Imports | JS | TypeScript | Swift |
| --- | --- | ---: | ---: | ---: |
| `export func add(x: Int32) -> Int32 { return x + 1 }` | Default | 417 | 372 | 165 |
| Same | Core | 229 | 75 | 104 |
| `export func greet(name: String) -> String { return "Hi " + name }` | Default | 493 | 377 | 171 |
| Same | Core | 305 | 80 | 110 |

Default imports expose `Result`. The JS files keep input validation for
the concrete argument. Neither example emits collection or scalar traversal
support.

### Traversal and snapshot probes

A separate host probe summed the values 0 through 1,023 in a
`MutableList<Int32>` and a `MutableMap<Int32, Int32>`. Both Node 26.3.0 and
optimized Swift 6.4.2 returned 523,776 for each variant. Instrumenting the
generated JS array snapshot call and `MapEntry` constructor gave these counts
per complete pass.

| Loop | Array snapshots | Meta map entry records |
| --- | ---: | ---: |
| Direct list traversal | 0 | 0 |
| Traverse `items.toList()` | 1 | 0 |
| Read `item.value` in a map loop | 0 | 0 |
| Pass `item` to an ordinary function | 0 | 1,024 |

In Swift, two live snapshots shared an array buffer before a write. With
the first snapshot retained, the next snapshot after `set(0, 9)` had a
different buffer address and the original element remained zero. The probe
compared addresses within nested `withUnsafeBufferPointer` scopes. These
counts and addresses cover container operations only. They exclude engine
iterator internals, host validation temporaries and allocator overhead.
