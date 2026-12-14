# Stress

Repeatedly updates 400 keyed rows to measure Reactor update and binding cost.

```powershell
cargo run -p reactor-stress --release
```

Each row has a text block, check box, button, progress bar, and text box. Each iteration rotates
the rows and updates their values. Every fifth iteration replaces 10 rows, and every 50th
replaces them all. After 300 iterations, the sample prints the elapsed time and closes.

Compare times on the same machine and build profile with other work stopped. Use a profiling build
(`cargo build --profile profiling -p reactor-stress`) to attribute time with a sampling profiler.
