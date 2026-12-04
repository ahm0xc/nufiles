# NuFiles: Electron vs GPUI

Measured 2026-12-04 on Apple M2, macOS 27.2.1.
Launch numbers are medians of 10 interleaved runs per app (first launch reported separately).

## Bundle

| | Electron | GPUI | Change |
| --- | ---: | ---: | --- |
| App on disk | 325.4 MB | 16.4 MB | 19.9× smaller |
| Download (zip) | 131.3 MB | 8.0 MB | 16.4× smaller |
| Largest file | 192.6 MB (Electron Framework) | 14.9 MB (nufiles) | |
| Files in bundle | 441 | 4 | |

## Launch and memory

| | Electron | GPUI | Change |
| --- | ---: | ---: | --- |
| Window on screen (median) | 550 ms | 254 ms | 2.2× faster |
| Window on screen (range) | 497–723 ms | 245–320 ms | |
| First launch after build | 1171 ms | 786 ms | |
| CPU spent starting up | 797 ms | 181 ms | 4.4× faster |
| Memory footprint, idle | 145 MB | 68 MB | 2.1× smaller |
| Resident memory, idle | 442 MB | 90 MB | 4.9× smaller |
| CPU while idle | 0.33% | 0.18% | |
| Processes | 4 | 1 | |
| Threads | 84 | 12 | |

## Core operations

Electron: node 24.22.3 (electron 44.11.6). GPUI: rust (nufiles-core, release). Medians of 7 warm runs.

| | Electron | GPUI | Change |
| --- | ---: | ---: | --- |
| List a folder (20,500 entries, stat + sort) | 68.0 ms | 33.5 ms | 2.0× faster |
| Sort it by kind | 14.3 ms | 7.4 ms | 1.9× faster |
| Search a 61,999-entry tree (no match, full walk) | 47.0 ms | 34.7 ms | 1.4× faster |
