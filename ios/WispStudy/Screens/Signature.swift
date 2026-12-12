import SwiftUI
import PhotosUI
import VisionKit
import PDFKit

/// Only black ink coverage survives the scan. The background is estimated around each pixel so a
/// shadow across the sheet doesn't turn into a rectangle around the signature.
struct Ink: Codable, Sendable, Equatable {
    let width: Int
    let height: Int
    let mask: Data
    var valid: Bool {
        (1...640).contains(width) && (1...360).contains(height) && mask.count == width * height && mask.contains { $0 > 0 }
    }

    static func extract(_ photo: UIImage) -> Ink? {
        let size = photo.size
        guard size.width > 0, size.height > 0 else { return nil }
        let scale = min(640 / size.width, 360 / size.height)
        let w = max(1, Int(size.width * scale)), h = max(1, Int(size.height * scale))
        let rect = CGRect(x: 0, y: 0, width: w, height: h)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let upright = UIGraphicsImageRenderer(size: rect.size, format: format).image { _ in photo.draw(in: rect) }
        var gray = [UInt8](repeating: 255, count: w * h)
        guard let image = upright.cgImage else { return nil }
        let drawn = gray.withUnsafeMutableBytes { buffer in
            guard let canvas = CGContext(data: buffer.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return false }
            canvas.draw(image, in: rect)
            return true
        }
        guard drawn else { return nil }
        let stride = w + 1
        var sum = [Int](repeating: 0, count: stride * (h + 1))
        for y in 0..<h {
            var line = 0
            for x in 0..<w {
                line += Int(gray[y*w+x])
                sum[(y+1)*stride+x+1] = sum[y*stride+x+1] + line
            }
        }
        var left = w, right = 0, top = h, bottom = 0, dark = 0
        for y in 0..<h {
            let a = max(0, y-14), b = min(h, y+15)
            for x in 0..<w {
                let l = max(0, x-14), r = min(w, x+15)
                let area = sum[b*stride+r] - sum[a*stride+r] - sum[b*stride+l] + sum[a*stride+l]
                let contrast = area / ((r-l)*(b-a)) - Int(gray[y*w+x])
                gray[y*w+x] = UInt8(clamping: (contrast - 18) * 5)
                if contrast > 40 {
                    dark += 1
                    left = min(left, x); right = max(right, x)
                    top = min(top, y); bottom = max(bottom, y)
                }
            }
        }
        guard dark > 24, right > left, bottom > top else { return nil }
        var data = Data()
        for y in top...bottom { data.append(contentsOf: gray[(y*w+left)...(y*w+right)]) }
        return Ink(width: right-left+1, height: bottom-top+1, mask: data)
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
                            Button("放弃这次扫描") { draft = nil }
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
