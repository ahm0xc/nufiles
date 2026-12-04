// Launches an app binary and measures what a user would notice:
//   - time from exec until its first window is on screen
//   - resident memory and footprint of the whole process tree once idle
//   - CPU used while sitting idle
// Usage: probe <binary> <runs> <settle-seconds> [args…]
// Prints one JSON object per run on stdout.

import AppKit
import CoreGraphics
import Darwin
import Foundation

func now() -> Double {
    var info = mach_timebase_info_data_t()
    mach_timebase_info(&info)
    return Double(mach_absolute_time()) * Double(info.numer) / Double(info.denom) / 1e6
}

/// Every process whose ancestry leads back to `root`, root included.
func processTree(_ root: pid_t) -> [pid_t] {
    let pipe = Pipe()
    let ps = Process()
    ps.executableURL = URL(fileURLWithPath: "/bin/ps")
    ps.arguments = ["-axo", "pid=,ppid="]
    ps.standardOutput = pipe
    try? ps.run()
    ps.waitUntilExit()
    let text = String(data: pipe.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
    var children: [pid_t: [pid_t]] = [:]
    for line in text.split(separator: "\n") {
        let parts = line.split(separator: " ", omittingEmptySubsequences: true)
        if parts.count == 2, let pid = pid_t(parts[0]), let ppid = pid_t(parts[1]) {
            children[ppid, default: []].append(pid)
        }
    }
    var result: [pid_t] = []
    var stack = [root]
    while let pid = stack.popLast() {
        result.append(pid)
        stack.append(contentsOf: children[pid] ?? [])
    }
    return result
}

struct Usage {
    var residentBytes: UInt64 = 0
    var footprintBytes: UInt64 = 0
    var cpuNanoseconds: UInt64 = 0
    var threads: Int = 0
}

let timebase: mach_timebase_info_data_t = {
    var info = mach_timebase_info_data_t()
    mach_timebase_info(&info)
    return info
}()

func usage(of pids: [pid_t]) -> Usage {
    var total = Usage()
    for pid in pids {
        var info = rusage_info_v4()
        let status = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) {
                proc_pid_rusage(pid, RUSAGE_INFO_V4, $0)
            }
        }
        if status == 0 {
            total.residentBytes += info.ri_resident_size
            total.footprintBytes += info.ri_phys_footprint
            // On Apple silicon these are Mach ticks, not nanoseconds.
            total.cpuNanoseconds += (info.ri_user_time + info.ri_system_time) * UInt64(timebase.numer) / UInt64(timebase.denom)
        }
        var task = proc_taskinfo()
        let size = Int32(MemoryLayout<proc_taskinfo>.size)
        if proc_pidinfo(pid, PROC_PIDTASKINFO, 0, &task, size) == size {
            total.threads += Int(task.pti_threadnum)
        }
    }
    return total
}

/// Whether any process in the tree owns a visible, on-screen window.
func hasWindow(_ pids: Set<pid_t>) -> Bool {
    guard let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] else {
        return false
    }
    for window in windows {
        guard let owner = window[kCGWindowOwnerPID as String] as? pid_t, pids.contains(owner) else { continue }
        let layer = window[kCGWindowLayer as String] as? Int ?? 0
        let alpha = window[kCGWindowAlpha as String] as? Double ?? 0
        if layer == 0 && alpha > 0 {
            if let bounds = window[kCGWindowBounds as String] as? [String: Double],
               (bounds["Width"] ?? 0) > 200, (bounds["Height"] ?? 0) > 200 {
                return true
            }
        }
    }
    return false
}

let arguments = CommandLine.arguments
guard arguments.count >= 4 else {
    FileHandle.standardError.write("usage: probe <binary> <runs> <settle-seconds> [args…]\n".data(using: .utf8)!)
    exit(2)
}
let binary = arguments[1]
let runs = Int(arguments[2]) ?? 5
let settle = Double(arguments[3]) ?? 5
let extra = Array(arguments.dropFirst(4))

for run in 0..<runs {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: binary)
    process.arguments = extra
    process.environment = ProcessInfo.processInfo.environment
    process.standardOutput = FileHandle.nullDevice
    process.standardError = FileHandle.nullDevice

    let start = now()
    try! process.run()
    let pid = process.processIdentifier

    var windowMs: Double? = nil
    var tree = Set([pid])
    while now() - start < 30_000 {
        if hasWindow(tree) {
            windowMs = now() - start
            break
        }
        // Electron's windows belong to the main process, but helpers start
        // early; re-reading the tree now and then keeps the check honest.
        if Int(now() - start) % 50 == 0 { tree = Set(processTree(pid)) }
        usleep(2_000)
    }

    // Let the app finish loading and go idle, then measure a quiet window.
    Thread.sleep(forTimeInterval: settle)
    let pids = processTree(pid)
    let before = usage(of: pids)
    let idleStart = now()
    Thread.sleep(forTimeInterval: 3)
    let after = usage(of: processTree(pid))
    let idleElapsed = now() - idleStart

    let cpuIdlePercent = Double(after.cpuNanoseconds &- before.cpuNanoseconds) / 1e6 / idleElapsed * 100

    let result: [String: Any] = [
        "run": run,
        "window_ms": windowMs ?? -1,
        "processes": pids.count,
        "threads": after.threads,
        "resident_mb": Double(after.residentBytes) / 1_048_576,
        "footprint_mb": Double(after.footprintBytes) / 1_048_576,
        "startup_cpu_ms": Double(before.cpuNanoseconds) / 1e6,
        "idle_cpu_percent": cpuIdlePercent,
    ]
    let data = try! JSONSerialization.data(withJSONObject: result, options: [.sortedKeys])
    print(String(data: data, encoding: .utf8)!)
    fflush(stdout)

    process.terminate()
    for child in pids where child != pid { kill(child, SIGTERM) }
    process.waitUntilExit()
    Thread.sleep(forTimeInterval: 1)
}
