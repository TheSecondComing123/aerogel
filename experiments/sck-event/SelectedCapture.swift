// Compile-only API/ownership proof. No executable, no capture starts on import.
import CoreMedia
import CoreVideo
import Foundation
import ScreenCaptureKit

// An owned CVPixelBuffer reference. Rust must adopt or release it on EVERY path.
typealias OwnedFrame = @convention(c) (UInt64, UnsafeMutableRawPointer) -> Void
typealias EndedStream = @convention(c) (UInt64) -> Void

@available(macOS 14.0, *)
final class SelectedCapture: NSObject, SCStreamOutput, SCStreamDelegate {
    private let generation: UInt64
    private let receive: OwnedFrame
    private let ended: EndedStream
    private let queue = DispatchQueue(label: "aerogel.sck.sample")
    private var stream: SCStream?

    init(generation: UInt64, receive: @escaping OwnedFrame, ended: @escaping EndedStream) {
        self.generation = generation
        self.receive = receive
        self.ended = ended
    }

    // Host must supply a filter returned by the system picker for an explicit
    // selection. Do not construct a filter from an enumeration in this proof.
    // Caller owns this object and calls start/stop on the main queue.
    func start(selected filter: SCContentFilter, fps: Int32, width: Int, height: Int) throws {
        precondition(stream == nil && width > 0 && height > 0 && width % 2 == 0 && height % 2 == 0)
        precondition(fps == 15 || fps == 60)
        let config = SCStreamConfiguration()
        config.width = width
        config.height = height
        config.minimumFrameInterval = CMTime(value: 1, timescale: fps)
        config.pixelFormat = kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
        config.queueDepth = 3
        config.showsCursor = true
        config.capturesAudio = false

        let next = SCStream(filter: filter, configuration: config, delegate: self)
        try next.addStreamOutput(self, type: .screen, sampleHandlerQueue: queue)
        stream = next
        next.startCapture { [generation = self.generation, ended = self.ended] error in
            if error != nil { ended(generation) }
        }
    }

    func stop() {
        // First terminalize the Rust generation/mailbox. No callbacks after
        // this point may forward a frame, even before stopCapture completes.
        ended(generation)
        guard let current = stream else { return }
        stream = nil
        current.stopCapture { _ in }
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        ended(generation)
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sampleBuffer: CMSampleBuffer,
                of outputType: SCStreamOutputType) {
        guard outputType == .screen, sampleBuffer.isValid,
              let attachments = CMSampleBufferGetSampleAttachmentsArray(sampleBuffer, createIfNecessary: false)
                    as? [[SCStreamFrameInfo: Any]],
              let frame = attachments.first,
              let rawStatus = frame[.status] as? Int,
              let status = SCFrameStatus(rawValue: rawStatus)
        else { return }
        // Fail closed on blank/suspended/stopped rather than leave prior content
        // published indefinitely. Event owner must unpublish when current ends.
        if status == .blank || status == .suspended || status == .stopped {
            ended(generation)
            return
        }
        guard status == .complete,
              let image = CMSampleBufferGetImageBuffer(sampleBuffer),
              CVPixelBufferGetPixelFormatType(image) == kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
        else { return }
        // SCK owns the sample's image reference. Retain before returning to SCK;
        // the callback receives one owned CF reference, does not get CPU pixels.
        receive(generation, Unmanaged.passRetained(image).toOpaque())
    }
}

// The native app owns picker UI on its main thread. This helper demonstrates
// official consent API only; no source enumeration, automatic calls or default source.
@available(macOS 14.0, *)
final class PickerProof: NSObject, SCContentSharingPickerObserver {
    private let picker = SCContentSharingPicker.shared
    var selected: ((SCContentFilter, SCStream?) -> Void)?
    var cancelled: ((SCStream?) -> Void)?
    var failed: (() -> Void)?

    func register() {
        picker.add(self)
        picker.isActive = true
    }

    // Called only in response to an explicit Share/Change action.
    func requestSelection() { picker.present() }

    func unregister() {
        picker.remove(self)
        picker.isActive = false
    }

    func contentSharingPicker(_ picker: SCContentSharingPicker,
                              didUpdateWith filter: SCContentFilter, for stream: SCStream?) {
        selected?(filter, stream)
    }

    func contentSharingPicker(_ picker: SCContentSharingPicker, didCancelFor stream: SCStream?) {
        cancelled?(stream)
    }

    func contentSharingPickerStartDidFailWithError(_ error: Error) { failed?() }
}
