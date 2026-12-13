import PDFKit
import XCTest
@testable import WispStudy

/// The columns of a large screen and what the stack keeps for its screens (docs/dev/mobile.md, "A large screen"):
/// which columns are drawn, what a sign does, where two columns meet on a screen that folds, and that what a screen
/// holds is there however the stack is drawn.
@MainActor
final class ColumnsTests: XCTestCase {
    private let library = Route.library(id: "L-1", name: "根尖")
    private let talk = Route.assistant(library: "L-1", paper: "P-1", conversation: nil, title: "题目")
    private let pdf = Route.pdf(PDFTarget(library: "L-1", paper: "P-1", file: "R-1", page: 3))

    private func beside() -> Router {
        let router = Router()
        router.panes = .wide
        router.path = [library, talk, pdf]
        return router
    }

    /// A conversation and its PDF have the window's two columns; the list, which gave its room up, has it again when
    /// one of them is put away, and each sign stands where its column comes back from.
    func testTheWindowHoldsTwoColumnsOfThree() {
        let router = beside()
        XCTAssertEqual(router.shown(in: .wide), [.opened, .sight])
        XCTAssertEqual(router.signs(of: .opened, in: .wide).leading, [PaneSign(column: .list, cells: 3, hidden: true), PaneSign(column: .opened, cells: 3, hidden: false)])
        XCTAssertEqual(router.signs(of: .sight, in: .wide).leading, [PaneSign(column: .sight, cells: 3, hidden: false)])

        router.toggle(.sight, in: .wide)
        XCTAssertEqual(router.shown(in: .wide), [.list, .opened])
        XCTAssertEqual(router.path, [library, talk, pdf], "put away is not closed")
        XCTAssertEqual(router.signs(of: .opened, in: .wide).trailing, [PaneSign(column: .sight, cells: 3, hidden: true)])
        router.toggle(.sight, in: .wide)
        XCTAssertEqual(router.shown(in: .wide), [.opened, .sight])

        router.toggle(.opened, in: .wide)
        XCTAssertEqual(router.shown(in: .wide), [.list, .sight])
        XCTAssertEqual(router.signs(of: .sight, in: .wide).leading, [PaneSign(column: .list, cells: 3, hidden: false), PaneSign(column: .opened, cells: 3, hidden: true)])
        router.toggle(.list, in: .wide)
        XCTAssertEqual(router.shown(in: .wide), [.sight], "the PDF has the whole width")
        router.toggle(.opened, in: .wide)
        XCTAssertEqual(router.shown(in: .wide), [.opened, .sight])
    }

    /// The list brought back where two columns stand comes in on its side, and the far one goes off on the other.
    func testTheListBroughtBackTakesThePDFsRoom() {
        let router = beside()
        router.toggle(.list, in: .wide)
        XCTAssertEqual(router.shown(in: .wide), [.list, .opened])
        router.toggle(.sight, in: .wide)
        XCTAssertEqual(router.shown(in: .wide), [.opened, .sight])
    }

    /// One of the two always stays, and what was put away is as new once the PDF is closed.
    func testOneOfTheTwoStaysAndClosingForgets() {
        let router = beside()
        router.toggle(.sight, in: .wide)
        router.toggle(.opened, in: .wide)
        XCTAssertEqual(router.shown(in: .wide), [.list, .sight], "putting the conversation away brings the PDF back")
        router.path.removeLast()
        XCTAssertEqual(router.shown(in: .wide), [.list, .opened])
        router.path.append(pdf)
        XCTAssertEqual(router.shown(in: .wide), [.opened, .sight])
    }

    /// Beside the list alone there is one sign, the list's, in the bar of what it opened, there or away.
    func testTheListsSignStandsBesideIt() {
        let router = Router()
        router.panes = .two
        router.path = [library]
        XCTAssertTrue(router.signs(of: .opened, in: .two).leading.isEmpty, "nothing open, nothing to make room for")
        router.push(.paper(library: "L-1", paper: "P-1", title: "题目"), fromList: true)
        XCTAssertEqual(router.signs(of: .opened, in: .two).leading, [PaneSign(column: .list, cells: 2, hidden: false)])
        XCTAssertTrue(router.signs(of: .list, in: .two).leading.isEmpty)
        router.toggle(.list, in: .two)
        XCTAssertEqual(router.shown(in: .two), [.opened])
        XCTAssertEqual(router.signs(of: .opened, in: .two).leading, [PaneSign(column: .list, cells: 2, hidden: true)])
        router.toggle(.opened, in: .two)
        XCTAssertEqual(router.shown(in: .two), [.opened], "the one column beside the list is not put away")
    }

    /// On a screen that folds, open, two columns meet at the fold; an iPad gives the PDF the more. The fold is in the
    /// middle of the screen, the bars at its side taken off the width laid out.
    func testTwoColumnsMeetAtTheFold() {
        XCTAssertEqual(Panes.of(width: 866, regular: true), .two)
        XCTAssertEqual(Panes.of(width: 866, regular: true, fold: .columns(at: 475.5)), .wide)
        XCTAssertEqual(Panes.of(width: 382, regular: false), .one, "closed, it is a phone")
        let folding = Panes.widths(of: 866, hinge: 475.5)
        XCTAssertEqual(folding.list, 475.5)
        XCTAssertEqual(folding.sight, 390.5)
        let glass = Panes.widths(of: 1210, hinge: nil)
        XCTAssertEqual(glass.list, 400)
        XCTAssertEqual(glass.sight, 1210 * 0.55, accuracy: 0.01)
    }

    /// Where the fold of a screen that folds stands to the window: from top to bottom on its side, across it half open
    /// and upright, and nowhere to keep clear of open flat and upright, closed, or on one glass. The way it runs is the
    /// window's, whatever the keyboard leaves of what is laid out.
    func testTheFoldIsTheMiddleOfTheScreen() {
        // An iPhone Duo on its side: 951 by 669, the bars at its side taking 85 points on the right.
        let side = CGRect(x: 0, y: 44, width: 866, height: 605)
        XCTAssertEqual(Fold.of(.open, frame: side, trailing: 85, bottom: 20), .columns(at: 475.5))
        XCTAssertEqual(Fold.of(.half, frame: side, trailing: 85, bottom: 20), .columns(at: 475.5), "half open on its side, a book")
        // Upright: 669 by 951, the status bar and a banner above what is laid out.
        let upright = CGRect(x: 0, y: 114, width: 669, height: 817)
        XCTAssertEqual(Fold.of(.half, frame: upright, trailing: 0, bottom: 20), .layers(at: 475.5))
        XCTAssertEqual(Fold.of(.open, frame: upright, trailing: 0, bottom: 20), .none, "flat, a page has the whole screen")
        XCTAssertEqual(Fold.of(.none, frame: upright, trailing: 0, bottom: 20), .none)
        // The keyboard up: less is laid out than is wide, and the fold still runs across.
        let typing = CGRect(x: 0, y: 114, width: 669, height: 480)
        XCTAssertEqual(Fold.of(.half, frame: typing, trailing: 0, bottom: 357), .layers(at: 475.5))
        XCTAssertEqual(Panes.of(width: 669, regular: false, fold: .layers(at: 475.5)), .wide, "two layers, however wide")
    }

    /// Half open and upright the columns are layers, the later over the earlier: their signs say so, and a screen
    /// that parts itself at the fold has both halves until the list is asked for, each time it is opened.
    func testLayersOfAPhoneHalfOpen() {
        let router = beside()
        router.fold = .layers(at: 475.5)
        XCTAssertEqual(router.shown(in: .wide), [.opened, .sight], "the PDF over its conversation")
        let sign = router.signs(of: .sight, in: .wide).leading[0]
        XCTAssertEqual(sign.symbol, "rectangle.topthird.inset.filled")
        XCTAssertEqual(router.signs(of: .opened, in: .wide).leading.map(\.symbol), ["rectangle.bottomthird.inset.filled", "rectangle.center.inset.filled"])

        let screening = Route.screening(library: "L-1", title: "根尖")
        router.path = [library]
        router.push(screening, fromList: true)
        XCTAssertEqual(router.shown(in: .wide), [.opened], "the paper above the fold and the decisions under it")
        router.toggle(.list, in: .wide)
        XCTAssertEqual(router.shown(in: .wide), [.list, .opened], "the list asked for")
        router.toggle(.list, in: .wide)
        XCTAssertEqual(router.shown(in: .wide), [.opened])
        router.toggle(.list, in: .wide)
        router.push(.paper(library: "L-1", paper: "P-1", title: "题目"), fromList: true)
        XCTAssertEqual(router.shown(in: .wide), [.list, .opened], "a paper is not such a screen")
        router.push(screening, fromList: true)
        XCTAssertEqual(router.shown(in: .wide), [.opened], "opened again, it has both halves again")

        router.fold = .columns(at: 475.5)
        XCTAssertEqual(router.shown(in: .wide), [.list, .opened], "on its side there is no fold across it")
    }

    /// One glass wide enough has room for three columns: the list, a paper and its PDF all stand, each until it is
    /// put away, and what is opened changes what they show, not how they stand.
    func testThreeColumnsOnAWideGlass() {
        XCTAssertEqual(Panes.room(.wide, width: 1210, fold: .none), 3, "an 11-inch iPad on its side")
        XCTAssertEqual(Panes.room(.wide, width: 1032, fold: .none), 2, "a 13-inch upright")
        XCTAssertEqual(Panes.room(.wide, width: 866, fold: .columns(at: 475.5)), 2, "two halves, however wide")
        let three = Panes.widths(of: 1210, hinge: nil, three: true)
        XCTAssertEqual(three.list, 400)
        XCTAssertEqual(three.sight, 810 * 0.55, accuracy: 0.01)

        let router = Router()
        router.panes = .wide
        router.room = 3
        let first = Route.paper(library: "L-1", paper: "P-1", title: "一")
        let second = Route.paper(library: "L-1", paper: "P-2", title: "二")
        let bare = Route.paper(library: "L-1", paper: "P-3", title: "三")
        let page = Route.pdf(PDFTarget(library: "L-1", paper: "P-1", file: "R-1", title: "一"))
        router.path = [library]
        router.push(first, fromList: true, pdf: true)
        XCTAssertEqual(router.path, [library, first], "no PDF was being read: the paper alone")
        // 读 PDF in the paper: the stack's own link.
        router.setRest([page])
        XCTAssertEqual(router.shown(in: .wide), [.list, .opened, .sight], "a paper beside its own PDF, the list still there")
        XCTAssertEqual(router.rest(in: .wide), [])

        // Another paper with a PDF: three columns still, its own PDF with it.
        router.push(second, fromList: true, pdf: true)
        XCTAssertEqual(router.path, [library, second, .pdf(PDFTarget(library: "L-1", paper: "P-2", file: "", title: "二"))])
        // The PDF put away stays away while papers are opened in turn.
        router.toggle(.sight, in: .wide)
        router.push(first, fromList: true, pdf: true)
        XCTAssertEqual(router.shown(in: .wide), [.list, .opened])
        router.toggle(.sight, in: .wide)
        XCTAssertEqual(router.shown(in: .wide), [.list, .opened, .sight])
        // A paper without one has the room alone, and the next with one is in three again.
        router.push(bare, fromList: true)
        XCTAssertEqual(router.path, [library, bare])
        router.push(second, fromList: true, pdf: true)
        XCTAssertEqual(router.shown(in: .wide), [.list, .opened, .sight])

        // What the paper opens goes over the paper; the PDF stays beside. Back, and it is beside the paper again.
        let ask = Route.assistant(library: "L-1", paper: "P-2", conversation: nil, title: "二")
        router.push(ask, fromList: false)
        XCTAssertEqual(router.path.suffix(3).map(\.sight), [false, false, true])
        XCTAssertEqual(router.rest(in: .wide), [ask])
        router.setRest([])
        XCTAssertEqual(router.path.count, 3)
        XCTAssertEqual(router.shown(in: .wide), [.list, .opened, .sight])
        // Another PDF opened there takes the PDF's place.
        let other = Route.pdf(PDFTarget(library: "L-1", paper: "P-2", file: "R-9"))
        router.setRest([other])
        XCTAssertEqual(router.path, [library, second, other])

        // The row of the paper whose PDF is open, a conversation between them: the paper beside its PDF again.
        router.push(ask, fromList: false)
        router.push(second, fromList: true, pdf: true)
        XCTAssertEqual(router.path, [library, second, other])

        // All three there, the list's sign puts the list away and nothing else.
        router.toggle(.list, in: .wide)
        XCTAssertEqual(router.shown(in: .wide), [.opened, .sight])
        router.toggle(.list, in: .wide)
        XCTAssertEqual(router.shown(in: .wide), [.list, .opened, .sight])
    }

    /// With room for two a paper's PDF goes over the paper, as before: only a conversation has its PDF beside it.
    func testTwoColumnsKeepAPaperUnderItsPDF() {
        let router = Router()
        router.panes = .wide
        let paper = Route.paper(library: "L-1", paper: "P-1", title: "一")
        router.path = [library]
        router.push(paper, fromList: true, pdf: true)
        router.setRest([pdf])
        XCTAssertEqual(router.shown(in: .wide), [.list, .opened])
        XCTAssertEqual(router.rest(in: .wide), [pdf], "the PDF over the paper, its back to the paper")
        router.push(.paper(library: "L-1", paper: "P-2", title: "二"), fromList: true, pdf: true)
        XCTAssertEqual(router.path.count, 2, "another paper comes alone")
    }

    private final class Held: Stacked {
        var leaves = 0
        func left() { leaves += 1 }
    }

    /// What a screen holds is the stack's for as long as its route is on it, however the stack is drawn: the same
    /// thing is given to a view made anew, and it is told when the route leaves.
    func testTheStackKeepsWhatAScreenHolds() {
        let router = beside()
        let held = router.keep(talk) { Held() }
        router.panes = .one
        XCTAssertTrue(router.keep(talk) { Held() } === held, "folded to one stack, the screen is made anew with what it held")
        router.toggle(.opened, in: .wide)
        router.path.removeLast()
        XCTAssertTrue(router.keep(talk) { Held() } === held)
        XCTAssertEqual(held.leaves, 0)
        router.path.removeLast()
        XCTAssertEqual(held.leaves, 1)
        XCTAssertFalse(router.keep(talk) { Held() } === held, "a screen on its way out is given something of its own, kept by nobody")
        XCTAssertEqual(held.leaves, 1)
    }

    /// An answer coming in is the conversation's: it stops when the conversation leaves the stack, not when its view goes.
    func testAnAnswerStopsWhenItsConversationLeaves() async {
        let router = beside()
        let conversation = router.keep(talk) { Talk(conversation: nil, ask: nil) }
        let running = Task<Void, Never> { _ = try? await Task.sleep(for: .seconds(60)) }
        conversation.running = running
        router.path.removeLast()
        XCTAssertFalse(running.isCancelled, "the PDF closed, the answer goes on")
        router.path.removeLast()
        XCTAssertTrue(running.isCancelled)
    }

    /// A PDF's view goes to the place another read: the same page, the same line at its top, at another width.
    func testAPDFGoesToThePlaceRead() throws {
        let url = try XCTUnwrap(Bundle.main.url(forResource: "fixtures", withExtension: nil)?.appendingPathComponent("demo-article.pdf"))
        let document = try XCTUnwrap(PDFDocument(url: url))
        func view(width: CGFloat) -> PDFKitView.LaidOutPDFView {
            let view = PDFKitView.LaidOutPDFView(frame: CGRect(x: 0, y: 0, width: width, height: 600))
            view.autoScales = true
            view.displayMode = .singlePageContinuous
            view.document = document
            view.layoutIfNeeded()
            return view
        }
        let place = PDFPlace(page: 2, down: 0.4, across: 0)
        for width in [380.0, 860.0] {
            let view = view(width: width)
            view.go(place)
            let read = try XCTUnwrap(view.read())
            XCTAssertEqual(read.page, 2)
            XCTAssertEqual(read.down, 0.4, accuracy: 0.01, "at \(width) points")
        }
    }

    /// 并排下一页: two pages across, the page and the next beside it, each half as wide, the line at the top the same;
    /// and one page across again.
    func testTheNextPageStandsBesideThePage() throws {
        let url = try XCTUnwrap(Bundle.main.url(forResource: "fixtures", withExtension: nil)?.appendingPathComponent("demo-article.pdf"))
        let document = try XCTUnwrap(PDFDocument(url: url))
        let view = PDFKitView.LaidOutPDFView(frame: CGRect(x: 0, y: 0, width: 780, height: 600))
        view.autoScales = true
        view.displayMode = .singlePageContinuous
        view.document = document
        view.layoutIfNeeded()
        // The second page: of the first pair it stands on the right.
        view.go(PDFPlace(page: 1, down: 0.3, across: 0))
        let one = view.scaleFactor
        XCTAssertEqual(view.seen, 2)

        view.show(spread: true)
        XCTAssertEqual(view.displayMode, .twoUpContinuous)
        XCTAssertEqual(view.scaleFactor, one / 2, accuracy: one * 0.05, "two pages in the width of one")
        var read = try XCTUnwrap(view.read())
        XCTAssertEqual(read.page, 0, "the place is the left page's, the second beside it")
        XCTAssertEqual(read.down, 0.3, accuracy: 0.01, "the same line at the top")
        XCTAssertEqual(view.seen, 1)

        view.show(spread: false)
        XCTAssertEqual(view.scaleFactor, one, accuracy: one * 0.01)
        read = try XCTUnwrap(view.read())
        XCTAssertEqual(read.page, 1, "back with nothing scrolled, it is the second page again")
        XCTAssertEqual(read.down, 0.3, accuracy: 0.01)

        // Scrolled between, the way back is from where it was scrolled to.
        view.show(spread: true)
        view.go(PDFPlace(page: 0, down: 0.1, across: 0))
        view.show(spread: false)
        read = try XCTUnwrap(view.read())
        XCTAssertEqual(read.page, 0)
        XCTAssertEqual(read.down, 0.1, accuracy: 0.01)
    }
}
