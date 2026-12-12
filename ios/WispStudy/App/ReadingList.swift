import Foundation
import PDFKit

/// Explicitly received documents belong to the phone, outside the disposable library cache.
@MainActor
@Observable
final class ReadingList {
    struct Item: Identifiable {
        let url: URL
        let title: String
        var id: URL { url }
    }

    let folder: URL
    private let files: PDFCache
    var items: [Item] = []
    var show = false
    var receiving = false
    var problem: String?
    var ink: Ink?

    init(folder: URL = URL.applicationSupportDirectory.appending(path: "Reading", directoryHint: .isDirectory)) {
        self.folder = folder
        files = PDFCache(folder: folder)
        var local = folder
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? local.setResourceValues(values)
        if let data = try? Data(contentsOf: folder.appending(path: "ink")),
           let saved = try? JSONDecoder().decode(Ink.self, from: data), saved.valid { ink = saved }
        reload()
    }

    func save(_ value: Ink?) throws {
        let path = folder.appending(path: "ink")
        if let value {
            try JSONEncoder().encode(value).write(to: path, options: [.atomic, .completeFileProtection])
        } else {
            try FileManager.default.removeItem(at: path)
        }
        ink = value
    }

    private func titleFile(_ url: URL) -> URL { url.deletingPathExtension().appendingPathExtension("title") }

    func reload() {
        let urls = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: [.creationDateKey])) ?? []
        func date(_ url: URL) -> Date { (try? url.resourceValues(forKeys: [.creationDateKey]).creationDate) ?? .distantPast }
        items = urls.filter { $0.pathExtension == "pdf" }.sorted { date($0) > date($1) }.compactMap {
            guard let title = try? String(contentsOf: titleFile($0), encoding: .utf8) else { return nil }
            return Item(url: $0, title: title)
        }
    }

    func receive(_ peer: RelayPeer) async {
        receiving = true
        defer { receiving = false }
        do {
            let waiting = try await peer.waitingPDFs()
            problem = nil
            for item in waiting {
                try Task.checkCancellation()
                let id = item["id"].text
                guard id.hasPrefix("wisp_"), id.count == 53, id.dropFirst(5).allSatisfy(\.isHexDigit) else { throw PeerError.broken() }
                let url = try await files.fetch(id, library: "", paper: "", peer: peer, reading: true) { _, _ in }
                try Task.checkCancellation()
                try item["title"].text.write(to: titleFile(url), atomically: true, encoding: .utf8)
                try await peer.received(id)
                reload()
            }
        } catch is CancellationError {
        } catch {
            problem = error.localizedDescription
            reload()
        }
    }

    /// Only delete the temporary copy iOS puts in this app's own Documents/Inbox.
    static func releaseInboxCopy(_ url: URL) {
        let inbox = URL.documentsDirectory.appending(path: "Inbox", directoryHint: .isDirectory)
        guard url.deletingLastPathComponent().standardizedFileURL.path == inbox.standardizedFileURL.path else { return }
        try? FileManager.default.removeItem(at: url)
    }

    @discardableResult
    func add(_ url: URL, title: String? = nil) -> Bool {
        let access = url.startAccessingSecurityScopedResource()
        defer { if access { url.stopAccessingSecurityScopedResource() } }
        let copy = folder.appending(path: UUID().uuidString + ".pdf")
        do {
            guard let doc = PDFDocument(url: url), doc.pageCount > 0 else { throw PeerError.broken() }
            try FileManager.default.copyItem(at: url, to: copy)
            try (title ?? url.lastPathComponent).write(to: titleFile(copy), atomically: true, encoding: .utf8)
            reload()
            problem = nil
            return true
        } catch {
            try? FileManager.default.removeItem(at: copy)
            problem = error.localizedDescription
            return false
        }
    }

    /// Move shares into the private list on foregrounding. Incomplete extension writes end in .part.
    func takeShared(from inbox: URL = OutboxStore.readingInbox) {
        let manager = FileManager.default
        let dirs = (try? manager.contentsOfDirectory(at: inbox, includingPropertiesForKeys: nil)) ?? []
        for dir in dirs where UUID(uuidString: dir.lastPathComponent) != nil {
            guard let pdf = (try? manager.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil))?.first(where: { $0.pathExtension.lowercased() == "pdf" }) else { continue }
            if add(pdf) {
                try? manager.removeItem(at: dir)
                show = true
            }
        }
    }

    func remove(_ item: Item) {
        do {
            try FileManager.default.removeItem(at: item.url)
            try? FileManager.default.removeItem(at: titleFile(item.url))
            reload()
        } catch { problem = error.localizedDescription }
    }
}
