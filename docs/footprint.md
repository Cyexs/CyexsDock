# Footprint measurements

Measured with `scripts\measure.ps1`: the app and all its WebView2 processes. TM memory = private working set (what Task Manager shows). Private bytes = committed memory. CPU = average over the run, as % of all logical CPUs. Watchdog = private bytes of the `--watchdog` copy.

| Label | Date | Version | Processes | Seconds | Avg TM memory MB | Max TM memory MB | Avg private bytes MB | Avg CPU % | Watchdog MB |
|---|---|---|---|---|---|---|---|---|---|
| 1.11.1 idle, notch closed | 2026-12-15 15:58 | 1.11.1 | 8 | 64 | 247.2 | 260.9 | 325.4 | 0.491 | - |
| 1.11.1 idle, sandbox start, GPU on | 2026-12-15 16:02 | 1.11.1 | 8 | 63 | 319.4 | 412.2 | 410.2 | 1.678 | - |
| 1.11.1 idle, sandbox start, GPU off (--disable-gpu) | 2026-12-15 16:04 | 1.11.1 | 8 | 61 | 192.3 | 211.1 | 249.5 | 1.450 | - |
| LTO + event-driven watcher + calm cat, idle | 2026-12-15 18:10 | 1.11.1 | 9 | 65 | 240.2 | 248.5 | 318.5 | 0.317 | 1.8 |
