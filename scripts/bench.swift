// How call apps on this Mac compare: room on disk, time until there is a window, and memory,
// processor and energy once open and left alone. Every app is measured the same way.
//
//   swiftc -O scripts/bench.swift -o target/bench && target/bench
//   target/bench Aerogel FaceTime  only these
//   target/bench now Aerogel 60    only looks at what an open app uses, say in a call
//
// It opens and quits each app eleven times, and leaves alone any that is open already.
import AppKit

let APPS = ["Aerogel", "FaceTime", "zoom.us", "Slack", "Telegram", "TencentMeeting"]
let TIMES = 10

struct Use {
    var memory = 0.0, seconds = 0.0, joules = 0.0, processes = 0
}

/// Who macOS holds responsible for a process: helpers and web views count for the app they serve.
typealias Responsible = @convention(c) (pid_t) -> pid_t
let responsible = unsafeBitCast(dlsym(dlopen(nil, RTLD_NOW), "responsibility_get_pid_responsible_for_pid"), to: Responsible.self)

let tick: Double = {
    var base = mach_timebase_info()
    mach_timebase_info(&base)
    return Double(base.numer) / Double(base.denom) / 1e9
}()

func family(_ app: pid_t) -> [pid_t] {
    var pids = [pid_t](repeating: 0, count: 8192)
    let n = proc_listallpids(&pids, Int32(pids.count * MemoryLayout<pid_t>.size))
    return pids.prefix(Int(n)).filter { $0 == app || responsible($0) == app }
}

func use(_ app: pid_t) -> Use {
    var all = Use()
    for pid in family(app) {
        var info = rusage_info_v6()
        let ok = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V6, $0) }
        }
        guard ok == 0 else { continue }
        all.memory += Double(info.ri_phys_footprint) / 1_048_576
        all.seconds += Double(info.ri_user_time + info.ri_system_time) * tick
        all.joules += Double(info.ri_energy_nj) / 1e9
        all.processes += 1
    }
    return all
}

/// Since the mouse, trackpad or keyboard was last used.
func untouched() -> Double {
    CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: CGEventType(rawValue: ~0)!)
}

/// What it uses over `seconds`: memory at the end, processor in % of one core, and watts.
func watch(_ app: pid_t, _ seconds: Double) -> String {
    let (before, from) = (use(app), Date())
    Thread.sleep(forTimeInterval: seconds)
    let (after, took) = (use(app), Date().timeIntervalSince(from))
    // An app that is drawing isn't idle, and Aerogel's blocks watch the mouse.
    let idle = untouched() > took ? "" : " (the mac was in use, so this isn't idle)"
    return String(
        format: "%.0f mb in %d processes, %.1f%% of a core, %.3f w\(idle)",
        after.memory, after.processes, (after.seconds - before.seconds) / took * 100, (after.joules - before.joules) / took)
}

func window(of app: pid_t) -> Bool {
    let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
    return list.contains {
        guard let owner = $0[kCGWindowOwnerPID as String] as? pid_t, owner == app || responsible(owner) == app,
            $0[kCGWindowLayer as String] as? Int == 0, ($0[kCGWindowAlpha as String] as? Double ?? 0) > 0,
            let box = $0[kCGWindowBounds as String] as? [String: Double]
        else { return false }
        return box["Width"]! > 200 && box["Height"]! > 150
    }
}

func wait(_ most: Double, until done: () -> Bool) -> Bool {
    let end = Date().addingTimeInterval(most)
    while !done() {
        if Date() > end { return false }
        usleep(3000)
    }
    return true
}

func open(_ url: URL) -> (app: NSRunningApplication, took: Double)? {
    var app: NSRunningApplication?
    let opened = DispatchSemaphore(value: 0)
    let from = Date()
    NSWorkspace.shared.openApplication(at: url, configuration: .init()) { running, _ in
        app = running
        opened.signal()
    }
    guard opened.wait(timeout: .now() + 20) == .success, let app else { return nil }
    guard wait(20, until: { window(of: app.processIdentifier) }) else {
        _ = quit(app)
        return nil
    }
    return (app, Date().timeIntervalSince(from))
}

func quit(_ app: NSRunningApplication) -> Bool {
    app.terminate()
    let gone = wait(12) { kill(app.processIdentifier, 0) != 0 }
    Thread.sleep(forTimeInterval: 0.7)
    return gone
}

func size(_ url: URL) -> Int {
    var bytes = 0
    for case let file as URL in FileManager.default.enumerator(at: url, includingPropertiesForKeys: [.totalFileAllocatedSizeKey])! {
        bytes += (try? file.resourceValues(forKeys: [.totalFileAllocatedSizeKey]).totalFileAllocatedSize) ?? 0
    }
    return Int((Double(bytes) / 1_048_576).rounded())
}

func find(_ name: String) -> URL? {
    ["/Applications", NSHomeDirectory() + "/Applications", "/System/Applications"].map { URL(fileURLWithPath: "\($0)/\(name).app") }
        .first { FileManager.default.fileExists(atPath: $0.path) }
}

func running(_ url: URL) -> NSRunningApplication? {
    let id = Bundle(url: url)?.bundleIdentifier ?? ""
    return NSRunningApplication.runningApplications(withBundleIdentifier: id).first
}

setbuf(stdout, nil)
let words = CommandLine.arguments
if words.count > 2, words[1] == "now" {
    let pid = pid_t(words[2]) ?? find(words[2]).flatMap(running)?.processIdentifier
    guard let pid else { fatalError("\(words[2]) isn't open") }
    print(words[2], watch(pid, words.count > 3 ? Double(words[3])! : 30))
    exit(0)
}

var apps: [(name: String, url: URL)] = []
for name in words.count > 1 ? Array(words.dropFirst()) : APPS {
    guard let url = find(name) else {
        print("\(name) isn't on this mac")
        continue
    }
    if running(url) != nil {
        print("\(name) is open, so it is left out. quit it to have it measured.")
        continue
    }
    apps.append((name, url))
}
// In turns, so that whatever else the Mac is doing hits them all. The first time is
// told apart: macOS has yet to read the app from disk, if it wasn't open since the Mac started.
var times: [String: [Double]] = [:]
// Still open, so it can't be opened anew.
var stuck: Set<String> = []
for round in 0...TIMES {
    print(round == 0 ? "opening each for the first time" : "round \(round) of \(TIMES)")
    for (name, url) in apps where !stuck.contains(name) {
        guard let (app, took) = open(url) else {
            print("  \(name): no window")
            continue
        }
        if round > 0 { times[name, default: []].append(took) } else { print(String(format: "  \(name): %.2f s", took)) }
        Thread.sleep(forTimeInterval: 0.5)
        if !quit(app) {
            print("  \(name) doesn't want to quit, so it isn't opened again")
            stuck.insert(name)
        }
    }
}
print("\nhands off the mouse and keyboard now, until this is done")
print("left alone for 15 s, then watched for 15 s")
for (name, url) in apps {
    let version = Bundle(url: url)?.infoDictionary?["CFBundleShortVersionString"] ?? "?"
    print("\n\(name) \(version)")
    // Most of an app of Apple's is in macOS itself, on disk and in memory.
    print(url.path.hasPrefix("/System") ? "  part of macos, so what it takes up isn't all counted" : "  \(size(url)) mb on disk")
    let all = (times[name] ?? []).sorted()
    if !all.isEmpty {
        print(String(format: "  %.2f s to a window (middle of %d, %.2f to %.2f)", (all[(all.count - 1) / 2] + all[all.count / 2]) / 2, all.count, all.first!, all.last!))
    }
    guard let (app, _) = open(url) else { continue }
    Thread.sleep(forTimeInterval: 15)
    print("  " + watch(app.processIdentifier, 15))
    _ = quit(app)
}
