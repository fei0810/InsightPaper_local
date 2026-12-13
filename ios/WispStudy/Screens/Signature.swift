import SwiftUI
import PhotosUI
import VisionKit
import PDFKit

/// Only black ink coverage survives the scan: how much ink is where, nothing of the paper. `extract` is the computer's
/// `wisp_core::ink::taken`, step for step and number for number; why each is there is said there.
struct Ink: Codable, Sendable, Equatable {
    let width: Int
    let height: Int
    let mask: Data
    var valid: Bool {
        (1...640).contains(width) && (1...360).contains(height) && mask.count == width * height && mask.contains { $0 > 0 }
    }

    static func extract(_ photo: UIImage) -> Ink? {
        let long = max(photo.size.width, photo.size.height) * photo.scale
        guard long > 0 else { return nil }
        let size = min(1, 3000 / long) * photo.scale
        let w = max(1, Int(photo.size.width * size)), h = max(1, Int(photo.size.height * size))
        var gray = [UInt8](repeating: 255, count: w * h)
        let drawn = gray.withUnsafeMutableBytes { buffer in
            guard let canvas = CGContext(data: buffer.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return false }
            // UIKit draws the photo the way up it was taken, over what is there.
            canvas.translateBy(x: 0, y: CGFloat(h))
            canvas.scaleBy(x: 1, y: -1)
            UIGraphicsPushContext(canvas)
            photo.draw(in: CGRect(x: 0, y: 0, width: w, height: h))
            UIGraphicsPopContext()
            return true
        }
        return drawn ? extract(gray, w, h) : nil
    }

    private static let reach = 12, line: UInt8 = 41

    static func extract(_ gray: [UInt8], _ width: Int, _ height: Int) -> Ink? {
        guard width > 0, height > 0, gray.count == width * height else { return nil }
        let scale = min(1, 800 / Double(max(width, height)))
        let w = max(1, Int(Double(width) * scale)), h = max(1, Int(Double(height) * scale))
        let seen = missing(shrunk(gray, width, (0, 0, Double(width), Double(height)), w, h), w, h, reach)
        guard let box = found(seen, w, h, max(line, UInt8(0.35 * pen(seen)))) else { return nil }
        let left = max(0, Double(box.left - 8) / scale), top = max(0, Double(box.top - 8) / scale)
        let right = min(Double(width), Double(box.right + 8) / scale), bottom = min(Double(height), Double(box.bottom + 8) / scale)
        let fit = min(1, 640 / (right - left), 360 / (bottom - top))
        let across = min(640, max(1, Int((right - left) * fit))), down = min(360, max(1, Int((bottom - top) * fit)))
        var ink = missing(shrunk(gray, width, (left, top, right, bottom), across, down), across, down, min(60, max(reach, Int((Double(reach) * fit / scale).rounded(.up)))))
        let dark = pen(ink)
        var edge = Box(left: across, top: down, right: 0, bottom: 0)
        for i in ink.indices {
            ink[i] = UInt8(min(255, max(0, (Double(ink[i]) - 0.35 * dark) / (0.4 * dark) * 255)))
            if ink[i] > 76 { edge.take(i % across, i / across) }
        }
        guard edge.right > edge.left, edge.bottom > edge.top else { return nil }
        var mask = Data()
        for y in edge.top..<edge.bottom { mask.append(contentsOf: ink[(y * across + edge.left)..<(y * across + edge.right)]) }
        return Ink(width: edge.right - edge.left, height: edge.bottom - edge.top, mask: mask)
    }

    private struct Box {
        var left: Int, top: Int, right: Int, bottom: Int
        mutating func take(_ x: Int, _ y: Int) {
            left = min(left, x); top = min(top, y); right = max(right, x + 1); bottom = max(bottom, y + 1)
        }
    }

    /// The value with `part` of them at or under it.
    private static func share(_ values: some Sequence<UInt8>, _ part: Double) -> Double {
        var counts = [Int](repeating: 0, count: 256)
        for value in values { counts[Int(value)] += 1 }
        var left = Int(Double(counts.reduce(0, +)) * part)
        for (value, count) in counts.enumerated() where count > 0 {
            if left <= count { return Double(value) }
            left -= count
        }
        return 255
    }

    private static func pen(_ ink: [UInt8]) -> Double { share(ink.lazy.filter { $0 > line }, 0.95) }

    /// A piece of a picture at `w` by `h`, each pixel the mean of what it stands for.
    private static func shrunk(_ gray: [UInt8], _ width: Int, _ area: (Double, Double, Double, Double), _ w: Int, _ h: Int) -> [UInt8] {
        func cut(_ from: Double, _ to: Double, _ n: Int, _ most: Int) -> [(Int, Int)] {
            let step = (to - from) / Double(n)
            return (0..<n).map { i in
                let a = min(most - 1, Int((from + Double(i) * step).rounded()))
                return (a, min(most, max(a + 1, Int((from + Double(i + 1) * step).rounded()))))
            }
        }
        let columns = cut(area.0, area.2, w, width), rows = cut(area.1, area.3, h, gray.count / width)
        var out = [UInt8](repeating: 0, count: w * h)
        gray.withUnsafeBufferPointer { gray in
            for (y, row) in rows.enumerated() {
                for (x, column) in columns.enumerated() {
                    var sum = 0
                    for v in row.0..<row.1 { for u in column.0..<column.1 { sum += Int(gray[v * width + u]) } }
                    out[y * w + x] = UInt8(sum / ((row.1 - row.0) * (column.1 - column.0)))
                }
            }
        }
        return out
    }

    /// The part of the paper's light missing at each pixel, of 255.
    private static func missing(_ gray: [UInt8], _ w: Int, _ h: Int, _ reach: Int) -> [UInt8] {
        let light = across(across(gray, w, reach, true), h, reach, true)
        let paper = across(across(light, w + 2 * reach, reach, false), h + 2 * reach, reach, false)
        let lit = share(paper, 0.95)
        return zip(gray, paper).map { g, p in Double(p) < 0.3 * lit || g >= p ? 0 : UInt8(Int(p - g) * 255 / Int(p)) }
    }

    /// Along each row the brightest within `reach` (longer by `reach` at both ends), or the darkest of those (shorter by
    /// as much), the rows written as columns.
    private static func across(_ gray: [UInt8], _ w: Int, _ reach: Int, _ light: Bool) -> [UInt8] {
        let h = gray.count / w, window = 2 * reach + 1, pad = light ? 2 * reach : 0
        let length = w + 2 * pad + 1 - window
        var out = [UInt8](repeating: 0, count: length * h)
        var best = [Int](repeating: 0, count: w + 2 * pad)
        gray.withUnsafeBufferPointer { gray in
            for y in 0..<h {
                var first = 0, last = 0
                func at(_ i: Int) -> UInt8 { gray[y * w + min(w - 1, max(0, i - pad))] }
                for i in 0..<(w + 2 * pad) {
                    let here = at(i)
                    while last > first, light ? at(best[last - 1]) <= here : at(best[last - 1]) >= here { last -= 1 }
                    best[last] = i
                    last += 1
                    if best[first] + window <= i { first += 1 }
                    if i + 1 >= window { out[(i + 1 - window) * h + y] = at(best[first]) }
                }
            }
        }
        return out
    }

    /// The box round every line in it, specks left out; nil when there is too little to be a signature.
    private static func found(_ ink: [UInt8], _ w: Int, _ h: Int, _ line: UInt8) -> Box? {
        var seen = [Bool](repeating: false, count: ink.count)
        var box = Box(left: w, top: h, right: 0, bottom: 0), all = 0
        for start in ink.indices where !seen[start] && ink[start] > line {
            seen[start] = true
            var piece = [start], next = 0
            while next < piece.count {
                let at = piece[next]
                next += 1
                for y in max(0, at / w - 1)..<min(h, at / w + 2) {
                    for x in max(0, at % w - 1)..<min(w, at % w + 2) where !seen[y * w + x] && ink[y * w + x] > line {
                        seen[y * w + x] = true
                        piece.append(y * w + x)
                    }
                }
            }
            guard piece.count >= 12 else { continue }
            all += piece.count
            for at in piece { box.take(at % w, at / w) }
        }
        return all > 24 ? box : nil
    }

    var image: UIImage {
        var rgba = Data(count: mask.count * 4)
        for (i, alpha) in mask.enumerated() { rgba[4*i+3] = alpha }
        guard valid, let provider = CGDataProvider(data: rgba as CFData),
              let cg = CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: 4 * width, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue), provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent) else { return UIImage() }
        return UIImage(cgImage: cg)
    }

    func rect(_ size: CGSize, _ centre: CGPoint, _ fraction: CGFloat) -> CGRect {
        let ratio = CGFloat(height) / CGFloat(width)
        let w = min(size.width * fraction, size.height / ratio)
        let h = w * ratio
        return CGRect(x: max(0, min(centre.x * size.width - w/2, size.width - w)), y: max(0, min(centre.y * size.height - h/2, size.height - h)), width: w, height: h)
    }

    /// PDFKit draws each page as PDF content, including its annotations. Keep the displayed crop and rotation.
    func signed(_ source: URL, index: Int, centre: CGPoint, fraction: CGFloat, to output: URL) throws {
        guard source != output, let doc = PDFDocument(url: source), !doc.isEncrypted, (0..<doc.pageCount).contains(index) else { throw PeerError.broken() }
        let pages = (0..<doc.pageCount).compactMap { doc.page(at: $0) }
        guard pages.count == doc.pageCount else { throw PeerError.broken() }
        let stamp = image
        try UIGraphicsPDFRenderer(bounds: .zero).writePDF(to: output) { renderer in
            for (i, page) in pages.enumerated() {
                let crop = page.bounds(for: .cropBox).size
                let size = page.rotation.isMultiple(of: 180) ? crop : CGSize(width: crop.height, height: crop.width)
                renderer.beginPage(withBounds: CGRect(origin: .zero, size: size), pageInfo: [:])
                let context = renderer.cgContext
                context.saveGState()
                context.translateBy(x: 0, y: size.height)
                context.scaleBy(x: 1, y: -1)
                page.draw(with: .cropBox, to: context)
                context.restoreGState()
                if i == index { stamp.draw(in: rect(size, centre, fraction)) }
            }
        }
    }
}

struct SignatureManager: View {
    var placing = false
    @State private var removing = false
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var scanning = false
    @State private var selected: PhotosPickerItem?
    @State private var draft: Ink?
    @State private var message: String?
    @State private var confirm = false
    @State private var sending = false

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    if VNDocumentCameraViewController.isSupported {
                        Button { scanning = true } label: { Label("扫描签名", systemImage: "camera") }
                    }
                    PhotosPicker(selection: $selected, matching: .images) { Label("从照片提取", systemImage: "photo") }
                    if model.hello?.signature == true, model.peer is RelayPeer {
                        Button { take() } label: { Label("从电脑取", systemImage: "desktopcomputer") }.disabled(sending)
                    }
                } footer: {
                    Text("在白纸上用深色笔签名，取景时只保留签名。只保存确认后的笔迹。")
                }
                if let ink = draft ?? model.reading.ink {
                    Section {
                        Image(uiImage: ink.image).resizable().scaledToFit().frame(maxWidth: .infinity, maxHeight: 120).padding().listRowBackground(Color.white)
                        if draft != nil {
                            Button("保存签名") {
                                do {
                                    try model.reading.save(ink)
                                    draft = nil
                                    message = nil
                                    if placing { dismiss() }
                                } catch { message = error.localizedDescription }
                            }
                            Button("放弃") { draft = nil }
                        } else {
                            if model.peer is RelayPeer {
                                Button("发到电脑") { confirm = true }.disabled(sending)
                            }
                            Button("删除本机签名", role: .destructive) { removing = true }.disabled(sending)
                        }
                    }
                }
                if let message { Text(verbatim: message) }
            }
            .navigationTitle("手写签名").navigationBarTitleDisplayMode(.inline)
            .toolbar { Button("完成") { dismiss() } }
            .confirmationDialog("删除本机签名？", isPresented: $removing, titleVisibility: .visible) {
                Button("删除", role: .destructive) {
                    do { try model.reading.save(nil); message = nil } catch { message = error.localizedDescription }
                }
            }
            .confirmationDialog("发送笔迹并替换电脑上保存的签名？", isPresented: $confirm, titleVisibility: .visible) {
                Button("发到电脑") {
                    guard let peer = model.peer as? RelayPeer, let ink = model.reading.ink else { return }
                    sending = true
                    Task {
                        defer { sending = false }
                        do { try await peer.sendSignature(ink); message = String(localized: "已发到电脑。") }
                        catch { message = error.localizedDescription }
                    }
                }
            } message: { Text(verbatim: model.pairing?.name ?? "") }
            .fullScreenCover(isPresented: $scanning) {
                ScanInk { photo in
                    scanning = false
                    if let photo { extract(photo) }
                }.ignoresSafeArea()
            }
            .task(id: selected) {
                guard let selected else { return }
                let data = try? await selected.loadTransferable(type: Data.self)
                extract(data.flatMap { UIImage(data: $0) })
                self.selected = nil
            }
        }
    }

    /// The computer's, looked at before it takes the place of the one here.
    private func take() {
        guard let peer = model.peer as? RelayPeer else { return }
        sending = true
        Task {
            defer { sending = false }
            do { draft = try await peer.takeSignature(); message = nil }
            catch { message = error.localizedDescription }
        }
    }

    private func extract(_ photo: UIImage?) {
        draft = photo.flatMap(Ink.extract)
        message = draft == nil ? String(localized: "没有识别到笔迹，请重新拍摄。") : nil
    }
}

private struct ScanInk: UIViewControllerRepresentable {
    let done: (UIImage?) -> Void
    func makeCoordinator() -> Coordinator { Coordinator(done) }
    func makeUIViewController(context: Context) -> VNDocumentCameraViewController {
        let camera = VNDocumentCameraViewController()
        camera.delegate = context.coordinator
        return camera
    }
    func updateUIViewController(_ uiViewController: VNDocumentCameraViewController, context: Context) {}
    final class Coordinator: NSObject, VNDocumentCameraViewControllerDelegate {
        let done: (UIImage?) -> Void
        init(_ done: @escaping (UIImage?) -> Void) { self.done = done }
        func documentCameraViewControllerDidCancel(_ controller: VNDocumentCameraViewController) { done(nil) }
        func documentCameraViewController(_ controller: VNDocumentCameraViewController, didFailWithError error: Error) { done(nil) }
        func documentCameraViewController(_ controller: VNDocumentCameraViewController, didFinishWith scan: VNDocumentCameraScan) {
            done(scan.pageCount > 0 ? scan.imageOfPage(at: 0) : nil)
        }
    }
}

struct SignSheet: View {
    let url: URL
    let title: String
    let start: Int
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var doc: PDFDocument?
    @State private var stamp: UIImage?
    @State private var preview: UIImage?
    @State private var index = 0
    @State private var centre = CGPoint(x: 0.7, y: 0.8)
    @State private var fraction: CGFloat = 0.24
    @State private var manage = false
    @State private var error: String?
    @State private var saving = false

    var body: some View {
        NavigationStack {
            VStack {
                if let preview {
                    GeometryReader { room in
                        let ratio = min(room.size.width / preview.size.width, room.size.height / preview.size.height)
                        let size = CGSize(width: preview.size.width * ratio, height: preview.size.height * ratio)
                        ZStack(alignment: .topLeading) {
                            Image(uiImage: preview).resizable().frame(width: size.width, height: size.height)
                            if let ink = model.reading.ink, let stamp {
                                let box = ink.rect(size, centre, fraction)
                                Image(uiImage: stamp).resizable().frame(width: box.width, height: box.height).position(x: box.midX, y: box.midY)
                            }
                        }
                        .frame(width: size.width, height: size.height)
                        .contentShape(Rectangle())
                        .gesture(DragGesture(minimumDistance: 0).onChanged { value in centre = CGPoint(x: value.location.x / size.width, y: value.location.y / size.height) })
                        .position(x: room.size.width / 2, y: room.size.height / 2)
                    }
                }
                if let doc {
                    HStack {
                        Button { flip(index-1) } label: { Image(systemName: "chevron.left") }.disabled(index == 0)
                        Text(verbatim: "\(index+1) / \(doc.pageCount)").monospacedDigit()
                        Button { flip(index+1) } label: { Image(systemName: "chevron.right") }.disabled(index+1 >= doc.pageCount)
                        Slider(value: $fraction, in: 0.05...0.85).accessibilityLabel(Text("签名大小"))
                    }
                }
                if let error { Text(verbatim: error).foregroundStyle(.red) }
                Text("拖动签名调整位置。签名是图像，副本会加入本机待读。").font(.footnote).foregroundStyle(.secondary)
                Button("手写签名") { manage = true }
            }
            .padding().background(Color(uiColor: .secondarySystemBackground))
            .navigationTitle("签署 PDF").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("取消") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { Button("另存副本") { save() }.disabled(saving || model.reading.ink == nil || preview == nil) }
            }
            .disabled(saving)
            .interactiveDismissDisabled(saving)
            .onChange(of: model.reading.ink, initial: true) { _, ink in stamp = ink?.image }
            .sheet(isPresented: $manage) { SignatureManager(placing: true) }
            .onAppear {
                guard doc == nil else { return }
                guard let pdf = PDFDocument(url: url), !pdf.isEncrypted, pdf.pageCount > 0 else { error = String(localized: "无法签署受保护或打不开的 PDF。"); return }
                doc = pdf
                flip(max(0, min(start-1, pdf.pageCount-1)))
                manage = model.reading.ink == nil
            }
        }
    }

    private func flip(_ i: Int) {
        guard let page = doc?.page(at: i) else { return }
        index = i
        preview = page.thumbnail(of: CGSize(width: 1500, height: 1500), for: .cropBox)
    }

    private func save() {
        guard let ink = model.reading.ink else { return }
        saving = true
        let file = URL.temporaryDirectory.appending(path: "Signed-\(UUID().uuidString.prefix(8)).pdf")
        Task {
            defer { saving = false; try? FileManager.default.removeItem(at: file) }
            do {
                try await Task.detached { [url, index, centre, fraction] in
                    try ink.signed(url, index: index, centre: centre, fraction: fraction, to: file)
                }.value
                let name = SharedPDF(url: url, title: title).stem
                if model.reading.add(file, title: String(localized: "\(name)（已签名）.pdf")) { dismiss() } else { self.error = model.reading.problem }
            } catch { self.error = error.localizedDescription }
        }
    }
}
