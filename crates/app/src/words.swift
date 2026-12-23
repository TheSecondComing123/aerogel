// What we say, written down by macOS on this Mac, for words.rs. Apple's speech models are only
// reached from Swift. Nothing here can ask a server: SpeechAnalyzer has no way to one.
import AVFoundation
import Speech
import os

/// Words as they are heard: with \u{1} before each one the Mac is unsure of, whether they are
/// settled, and how many seconds of sound have gone in since the last of them.
public typealias Heard = @convention(c) (UnsafePointer<CChar>, Bool, Double) -> Void
/// Whether these samples, 16000 a second, are someone talking.
public typealias Talking = @convention(c) (UnsafePointer<Int16>, Int) -> Bool
/// 0: this Mac can't. 1: it can. 2: it can once macOS has fetched the language.
public typealias Able = @convention(c) (Int32) -> Void

/// Below this a word is shown faded.
// ponytail: a guess. On clear voices right words score from 0.35 up, so tune it on real ones.
private let unsure = 0.3

// The models came with macOS 26, and so did the compiler that knows of them. Built with an older
// one, the app says this Mac can't.
#if compiler(>=6.2)
@available(macOS 26, *)
private func transcriber() async -> SpeechTranscriber? {
    guard SpeechTranscriber.isAvailable, let locale = await SpeechTranscriber.supportedLocale(equivalentTo: .current) else { return nil }
    return SpeechTranscriber(locale: locale, transcriptionOptions: [], reportingOptions: [.volatileResults, .fastResults], attributeOptions: [.audioTimeRange, .transcriptionConfidence])
}

@available(macOS 26, *)
private func able(fetch: Bool) async -> Int32 {
    guard let transcriber = await transcriber() else { return 0 }
    let status = { await AssetInventory.status(forModules: [transcriber]) }
    // Already on this Mac, for dictation or another app: it only has to be told that we use it too.
    if await status() == .supported, let locale = transcriber.selectedLocales.first, await SpeechTranscriber.installedLocales.contains(locale) {
        _ = try? await AssetInventory.reserve(locale: locale)
    }
    if fetch, await status() != .installed {
        do {
            try await AssetInventory.assetInstallationRequest(supporting: [transcriber])?.downloadAndInstall()
        } catch {
            NSLog("words: %@", "\(error)")
        }
    }
    switch await status() {
    case .unsupported: return 0
    case .installed: return 1
    default: return 2
    }
}


@available(macOS 26, *)
private final class Scribe: @unchecked Sendable {
    static let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16000, channels: 1, interleaved: false)!
    /// Only with the real microphone.
    var engine: AVAudioEngine?
    let feed: AsyncStream<AnalyzerInput>.Continuation
    let talking: Talking
    /// Samples gone in.
    let fed = OSAllocatedUnfairLock(initialState: 0)
    /// Held back one step, so the start of a word isn't lost before it is known to be one.
    var last: (AVAudioPCMBuffer, Bool)?
    var converter: AVAudioConverter?
    var file: Task<Void, Never>?

    init(file: String?, talking: Talking, heard: Heard) {
        let (inputs, feed) = AsyncStream<AnalyzerInput>.makeStream()
        (self.feed, self.talking) = (feed, talking)
        let fed = fed
        Task {
            guard let transcriber = await transcriber() else { return }
            let analyzer = SpeechAnalyzer(modules: [transcriber])
            let reading = Task {
                do {
                    for try await result in transcriber.results {
                        var text = ""
                        for run in result.text.runs {
                            let words = String(result.text[run.range].characters)
                            let faded = (run.transcriptionConfidence ?? 1) < unsure
                            text += faded ? words.split(separator: " ", omittingEmptySubsequences: false).map { $0.isEmpty ? "" : "\u{1}" + $0 }.joined(separator: " ") : words
                        }
                        heard(text, result.isFinal, Double(fed.withLock { $0 }) / 16000 - result.range.end.seconds)
                    }
                } catch {
                    NSLog("words: %@", "\(error)")
                }
            }
            do {
                _ = try await analyzer.analyzeSequence(inputs)
                try await analyzer.finalizeAndFinishThroughEndOfInput()
            } catch {
                NSLog("words: %@", "\(error)")
                await analyzer.cancelAndFinishNow()
            }
            await reading.value
        }
        #if SHOT
        if let file {
            self.file = Task { await self.play(file) }
            return
        }
        #endif
        let engine = AVAudioEngine()
        self.engine = engine
        // ponytail: the Mac's own choice of microphone, which AVAudioEngine can't be talked out of.
        // If another is picked in the app, the words are of what this one hears.
        engine.inputNode.installTap(onBus: 0, bufferSize: 4800, format: nil) { [weak self] sound, _ in self?.take(sound) }
        do { try engine.start() } catch { NSLog("words: %@", "\(error)") }
    }

    /// Takes sound as it comes, and passes on what is talking.
    func take(_ sound: AVAudioPCMBuffer) {
        if converter?.inputFormat != sound.format {
            converter = AVAudioConverter(from: sound.format, to: Self.format)
        }
        let room = AVAudioFrameCount(Double(sound.frameLength) * 16000 / sound.format.sampleRate) + 64
        guard let converter, let ours = AVAudioPCMBuffer(pcmFormat: Self.format, frameCapacity: room) else { return }
        var given = false
        converter.convert(to: ours, error: nil) { _, status in
            status.pointee = given ? .noDataNow : .haveData
            defer { given = true }
            return given ? nil : sound
        }
        guard ours.frameLength > 0, let samples = ours.int16ChannelData?[0] else { return }
        let count = Int(ours.frameLength)
        let now = talking(samples, count)
        if let (before, then) = last {
            if !(then || now), let quiet = before.int16ChannelData?[0] {
                quiet.update(repeating: 0, count: Int(before.frameLength))
            }
            fed.withLock { $0 += Int(before.frameLength) }
            feed.yield(AnalyzerInput(buffer: before))
        }
        last = (ours, now)
    }

    #if SHOT
    /// A file in place of the microphone, at the speed it was said, then quiet.
    func play(_ path: String) async {
        guard let file = try? AVAudioFile(forReading: URL(fileURLWithPath: path)) else { return NSLog("words: no %@", path) }
        let step = AVAudioFrameCount(file.processingFormat.sampleRate / 10)
        while !Task.isCancelled, let sound = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: step) {
            try? file.read(into: sound, frameCount: step)
            sound.frameLength = step
            take(sound)
            try? await Task.sleep(nanoseconds: 100_000_000)
        }
    }
    #endif

    func stop() {
        file?.cancel()
        engine?.inputNode.removeTap(onBus: 0)
        engine?.stop()
        feed.finish()
    }
}

nonisolated(unsafe) private var scribe: AnyObject?

@_cdecl("words_check")
public func check(fetch: Bool, done: Able) {
    guard #available(macOS 26, *) else { return done(0) }
    Task { done(await able(fetch: fetch)) }
}

/// Starts listening to the microphone, or to `file` in a test build. Call `words_stop` first if it runs.
@_cdecl("words_start")
public func start(file: UnsafePointer<CChar>?, talking: Talking, heard: Heard) {
    guard #available(macOS 26, *) else { return }
    scribe = Scribe(file: file.map { String(cString: $0) }, talking: talking, heard: heard)
}

/// What was said up to now still comes.
@_cdecl("words_stop")
public func stop() {
    guard #available(macOS 26, *) else { return }
    (scribe as? Scribe)?.stop()
    scribe = nil
}
#else
@_cdecl("words_check") public func check(fetch: Bool, done: Able) { done(0) }
@_cdecl("words_start") public func start(file: UnsafePointer<CChar>?, talking: Talking, heard: Heard) {}
@_cdecl("words_stop") public func stop() {}
#endif
