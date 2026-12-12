import XCTest
import PDFKit
@testable import WispStudy

@MainActor
final class ReadingListTests: XCTestCase {
    func testCropAndKeepOnlyInk() throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: folder) }
        let page = UIGraphicsImageRenderer(size: CGSize(width: 320, height: 180))
        let blank = page.image { renderer in
            UIColor.white.setFill()
            renderer.fill(CGRect(x: 0, y: 0, width: 320, height: 180))
        }
        XCTAssertNil(Ink.extract(blank))
        let ink = try XCTUnwrap(Ink.extract(page.image { renderer in
            blank.draw(at: .zero)
            UIColor.black.setFill()
            renderer.fill(CGRect(x: 30, y: 60, width: 100, height: 4))
            renderer.fill(CGRect(x: 30, y: 60, width: 4, height: 30))
        }))
        XCTAssertEqual(ink.width, 200, accuracy: 3)
        XCTAssertEqual(ink.height, 60, accuracy: 3)
        XCTAssertGreaterThan(ink.mask[100 + ink.width * 4], 200)
        XCTAssertEqual(ink.mask[100 + ink.width * 40], 0)
        let list = ReadingList(folder: folder)
        try list.save(ink)
        XCTAssertEqual(ReadingList(folder: folder).ink, ink)
        try list.save(nil)
        XCTAssertNil(ReadingList(folder: folder).ink)
    }

    func testSigningPreservesOriginalPageCountAndPlacement() throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString)
        let list = ReadingList(folder: folder)
        defer { try? FileManager.default.removeItem(at: folder) }
        let original = folder.appending(path: "in.pdf")
        let output = folder.appending(path: "out.pdf")
        let page = CGRect(x: 0, y: 0, width: 200, height: 300)
        let data = UIGraphicsPDFRenderer(bounds: page).pdfData { renderer in
            renderer.beginPage()
            renderer.beginPage()
            UIColor.black.setFill()
            renderer.fill(CGRect(x: 4, y: 6, width: 6, height: 6))
        }
        let doc = try XCTUnwrap(PDFDocument(data: data))
        let second = try XCTUnwrap(doc.page(at: 1))
        second.rotation = 90
        XCTAssertTrue(doc.write(to: original))
        let before = try Data(contentsOf: original)
        let ink = Ink(width: 2, height: 1, mask: Data([255,255]))
        try ink.signed(original, index: 1, centre: CGPoint(x: 0.25, y: 0.6), fraction: 0.2, to: output)
        XCTAssertEqual(try Data(contentsOf: original), before)
        let copy = try XCTUnwrap(PDFDocument(url: output))
        XCTAssertEqual(copy.pageCount, 2)
        let signed = try XCTUnwrap(copy.page(at: 1))
        let size = CGSize(width: 300, height: 200)
        XCTAssertEqual(signed.bounds(for: .cropBox).size, size)
        let preview = second.thumbnail(of: CGSize(width: 1500, height: 1500), for: .cropBox)
        XCTAssertEqual(preview.size.width / preview.size.height, 1.5, accuracy: 0.01)
        let drawn = try XCTUnwrap(signed.thumbnail(of: size, for: .cropBox).cgImage)
        var gray = [UInt8](repeating: 255, count: 300*200)
        let canvas = try XCTUnwrap(CGContext(data: &gray, width: 300, height: 200, bitsPerComponent: 8, bytesPerRow: 300, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: 0))
        canvas.draw(drawn, in: CGRect(origin: .zero, size: size))
        XCTAssertLessThan(gray[120*300+75], 50)
        XCTAssertLessThan(gray[7*300+291], 50)
        XCTAssertGreaterThan(gray[80*300+75], 200)
        let inbox = folder.appending(path: "shared")
        try OutboxStore.keepForReading(output, name: "Signed.pdf", folder: inbox)
        list.takeShared(from: inbox)
        list.takeShared(from: inbox)
        XCTAssertEqual(list.items.first?.title, "Signed.pdf")
        XCTAssertEqual(ReadingList(folder: folder).items.count, 1)
        list.remove(try XCTUnwrap(list.items.first))
        XCTAssertTrue(list.items.isEmpty)
    }
}
