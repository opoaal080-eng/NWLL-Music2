import SwiftUI
import UIKit
import UniformTypeIdentifiers
import AVFoundation

// Ask the provider for a copy rather than a security-scoped open-in-place reference.
// The broad type permits MP3/FLAC files from providers that label them as generic data.
struct AudioDocumentPicker: UIViewControllerRepresentable {
    let completion: (URL?) -> Void
    func makeCoordinator() -> Coordinator { Coordinator(completion: completion) }
    func makeUIViewController(context: Context) -> UIDocumentPickerViewController {
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.item], asCopy: true)
        picker.allowsMultipleSelection = false
        picker.delegate = context.coordinator
        return picker
    }
    func updateUIViewController(_ controller: UIDocumentPickerViewController, context: Context) {}
    final class Coordinator: NSObject, UIDocumentPickerDelegate {
        let completion: (URL?) -> Void
        init(completion: @escaping (URL?) -> Void) { self.completion = completion }
        func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
            completion(urls.first)
        }
        func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
            completion(nil)
        }
    }
}

enum AudioImport {
    static func copyAndPrepare(_ source: URL, to folder: URL) throws -> URL {
        let scoped = source.startAccessingSecurityScopedResource()
        defer { if scoped { source.stopAccessingSecurityScopedResource() } }
        let fm = FileManager.default
        try fm.createDirectory(at: folder, withIntermediateDirectories: true)
        let values = try? source.resourceValues(forKeys: [.isDirectoryKey, .contentTypeKey])
        if values?.isDirectory == true { throw SyncError.message("Выбери аудиофайл, а не папку.") }
        let sourceExtension = source.pathExtension.lowercased()
        let ext = sourceExtension.isEmpty ? (values?.contentType?.preferredFilenameExtension ?? "audio") : sourceExtension
        let safeExt = String(ext.filter { $0.isASCII && ($0.isLetter || $0.isNumber) }.prefix(12))
        let stem = UUID().uuidString
        let local = folder.appendingPathComponent(stem).appendingPathExtension(safeExt.isEmpty ? "audio" : safeExt)
        let wav = folder.appendingPathComponent(stem + "-decoded").appendingPathExtension("wav")
        do {
            var coordinatedError: NSError?
            var copyError: Error?
            let coordinator = NSFileCoordinator(filePresenter: nil)
            coordinator.coordinate(readingItemAt: source, options: [], error: &coordinatedError) { readable in
                do { try fm.copyItem(at: readable, to: local) }
                catch { copyError = error }
            }
            if let error = coordinatedError { throw error }
            if let error = copyError { throw error }
            guard fm.fileExists(atPath: local.path) else { throw SyncError.message("Файловый провайдер не передал данные.") }
            if let player = try? AVAudioPlayer(contentsOf: local), player.duration.isFinite, player.duration > 0 {
                return local
            }
            // Fallback: decode supported Core Audio formats to a local PCM WAV.
            do {
                let input = try AVAudioFile(forReading: local, commonFormat: .pcmFormatFloat32, interleaved: false)
                let format = input.processingFormat
                let output = try AVAudioFile(forWriting: wav, settings: format.settings, commonFormat: .pcmFormatFloat32, interleaved: false)
                guard let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 16384) else {
                    throw SyncError.message("Не удалось создать аудиобуфер.")
                }
                while input.framePosition < input.length {
                    try input.read(into: buffer, frameCount: buffer.frameCapacity)
                    if buffer.frameLength == 0 { break }
                    try output.write(from: buffer)
                }
                guard output.length > 0 else { throw SyncError.message("Аудиофайл пуст.") }
            } catch {
                throw SyncError.message("Не удалось декодировать аудио. Проверь формат MP3, WAV, FLAC или M4A. \(error.localizedDescription)")
            }
            try? fm.removeItem(at: local)
            return wav
        } catch {
            try? fm.removeItem(at: local)
            try? fm.removeItem(at: wav)
            throw error
        }
    }
}
