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
private final class Scribe: NSObject, AVCaptureAudioDataOutputSampleBufferDelegate, @unchecked Sendable {
    static let rate = 16000.0
    static let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: rate, channels: 1, interleaved: false)!
    /// How much is held back, so the start of a word isn't lost before it is known to be one.
    static let back = Int(rate * 0.3)
    let session = AVCaptureSession()
    /// Sound comes here, and the microphone is changed here.
    let line = DispatchQueue(label: "words")
    /// What the microphone picked in the app is called. None is the Mac's own choice.
    let mic: String?
    let feed: AsyncStream<AnalyzerInput>.Continuation
    let talking: Talking
    /// Samples gone in.
    let fed = OSAllocatedUnfairLock(initialState: 0)
    var held: [(AVAudioPCMBuffer, Bool)] = []
    var file: Task<Void, Never>?

    init(file: String?, mic: String?, talking: Talking, heard: Heard) {
        let (inputs, feed) = AsyncStream<AnalyzerInput>.makeStream()
        (self.feed, self.mic, self.talking) = (feed, mic, talking)
        super.init()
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
        let output = AVCaptureAudioDataOutput()
        output.audioSettings = [
            AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: Self.rate, AVNumberOfChannelsKey: 1,
            AVLinearPCMBitDepthKey: 16, AVLinearPCMIsFloatKey: false, AVLinearPCMIsBigEndianKey: false, AVLinearPCMIsNonInterleaved: false,
        ]
        output.setSampleBufferDelegate(self, queue: line)
        session.addOutput(output)
        for change in [AVCaptureDevice.wasConnectedNotification, AVCaptureDevice.wasDisconnectedNotification] {
            NotificationCenter.default.addObserver(self, selector: #selector(changed), name: change, object: nil)
        }
        line.async {
            self.listen()
            self.session.startRunning()
        }
    }

    /// The Mac takes a moment to settle on a new microphone.
    @objc func changed() {
        line.asyncAfter(deadline: .now() + 0.5) { self.listen() }
    }

    /// Listens to the microphone the call has, or else the Mac's.
    func listen() {
        let all = AVCaptureDevice.DiscoverySession(deviceTypes: [.microphone, .external], mediaType: .audio, position: .unspecified).devices
        guard let mic = all.first(where: { $0.localizedName == mic }) ?? .default(for: .audio) else { return }
        let old = session.inputs.first as? AVCaptureDeviceInput
        if old?.device == mic { return }
        session.beginConfiguration()
        if let old { session.removeInput(old) }
        do { session.addInput(try AVCaptureDeviceInput(device: mic)) } catch { NSLog("words: %@", "\(error)") }
        session.commitConfiguration()
    }

    func captureOutput(_ output: AVCaptureOutput, didOutput sound: CMSampleBuffer, from connection: AVCaptureConnection) {
        let count = AVAudioFrameCount(CMSampleBufferGetNumSamples(sound))
        guard count > 0, let ours = AVAudioPCMBuffer(pcmFormat: Self.format, frameCapacity: count) else { return }
        ours.frameLength = count
        guard CMSampleBufferCopyPCMDataIntoAudioBufferList(sound, at: 0, frameCount: Int32(count), into: ours.mutableAudioBufferList) == noErr else { return }
        take(ours)
    }

    /// Takes sound as it comes, and passes on what is us talking. The rest goes in as quiet.
    func take(_ sound: AVAudioPCMBuffer) {
        guard let samples = sound.int16ChannelData?[0] else { return }
        held.append((sound, talking(samples, Int(sound.frameLength))))
        var after = held.dropFirst().reduce(0) { $0 + Int($1.0.frameLength) }
        while after >= Self.back {
            let any = held.contains { $0.1 }
            let (first, _) = held.removeFirst()
            if !any, let quiet = first.int16ChannelData?[0] {
                quiet.update(repeating: 0, count: Int(first.frameLength))
            }
            fed.withLock { $0 += Int(first.frameLength) }
            feed.yield(AnalyzerInput(buffer: first))
            after -= Int(held.first?.0.frameLength ?? 0)
        }
    }

    #if SHOT
    /// A file in place of the microphone, 16000 samples a second, at the speed it was said, then quiet.
    func play(_ path: String) async {
        guard let file = try? AVAudioFile(forReading: URL(fileURLWithPath: path), commonFormat: .pcmFormatInt16, interleaved: false), file.processingFormat == Self.format else { return NSLog("words: no %@", path) }
        while !Task.isCancelled, let sound = AVAudioPCMBuffer(pcmFormat: Self.format, frameCapacity: 1600) {
            try? file.read(into: sound, frameCount: 1600)
            sound.frameLength = 1600
            take(sound)
            try? await Task.sleep(nanoseconds: 100_000_000)
        }
    }
    #endif

    func stop() {
        NotificationCenter.default.removeObserver(self)
        file?.cancel()
        // Not on the thread that draws: it waits for the microphone.
        line.async {
            self.session.stopRunning()
            self.feed.finish()
        }
    }
}

nonisolated(unsafe) private var scribe: AnyObject?

@_cdecl("words_check")
public func check(fetch: Bool, done: Able) {
    guard #available(macOS 26, *) else { return done(0) }
    Task { done(await able(fetch: fetch)) }
}

/// Starts listening to the microphone called `mic`, or to `file` in a test build. Call `words_stop` first if it runs.
@_cdecl("words_start")
public func start(file: UnsafePointer<CChar>?, mic: UnsafePointer<CChar>?, talking: Talking, heard: Heard) {
    guard #available(macOS 26, *) else { return }
    scribe = Scribe(file: file.map { String(cString: $0) }, mic: mic.map { String(cString: $0) }, talking: talking, heard: heard)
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
@_cdecl("words_start") public func start(file: UnsafePointer<CChar>?, mic: UnsafePointer<CChar>?, talking: Talking, heard: Heard) {}
@_cdecl("words_stop") public func stop() {}
#endif
