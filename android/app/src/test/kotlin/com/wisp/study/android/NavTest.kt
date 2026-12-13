package com.wisp.study.android

import com.wisp.study.android.ui.Nav
import com.wisp.study.android.ui.Panes
import com.wisp.study.android.ui.Route
import com.wisp.study.remote.OpenLink
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The one stack as a large screen draws it: the list on the left, what it opened on the right ([Nav]). */
class NavTest {
    private val library = Route.Library("L-1", "根尖")
    private val other = Route.Library("L-2", "叶片")
    private fun paper(id: String) = Route.Paper("L-1", id, "题目 $id")
    private val talk = Route.Conversation("L-1", "C-1", null)

    private fun Nav.routes() = stack.map { it.route }

    /** The shelf's screen, then [routes] each opened from the screen on top, as taps do. */
    private fun nav(panes: Panes, vararg routes: Route) = Nav().apply {
        this.panes = panes
        routes.forEach { push(it, from = top) }
    }

    @Test
    fun onePaneIsAStack() {
        val nav = nav(Panes.ONE, library, paper("P-1"))
        nav.push(paper("P-2"), from = nav.stack[1])
        assertEquals(listOf(Route.Shelf, library, paper("P-1"), paper("P-2")), nav.routes())
        nav.close(nav.top)
        assertEquals(paper("P-1"), nav.top.route)
    }

    @Test
    fun aListOpensInPlaceOfWhatWasOpen() {
        val nav = nav(Panes.TWO, library, paper("P-1"))
        assertEquals(library, nav.list.route)
        assertEquals(paper("P-1"), nav.opened?.route)
        // Another paper of the list on the left: it takes the right pane, back does not lead to the first.
        nav.push(paper("P-2"), from = nav.list)
        assertEquals(listOf(Route.Shelf, library, paper("P-2")), nav.routes())
        // What the paper opens goes over it on the right.
        nav.push(talk, from = nav.top)
        assertEquals(talk, nav.opened?.route)
        assertEquals(library, nav.list.route)
    }

    @Test
    fun theListPutAwayComesBackWithNothingOpen() {
        val nav = nav(Panes.TWO, library, paper("P-1"))
        nav.listHidden = true
        // Another paper, or a PDF over it, keeps the list away.
        nav.push(paper("P-2"), from = nav.list)
        assertTrue(nav.listHidden)
        nav.push(Route.Pdf(com.wisp.study.android.ui.PdfTarget("L-1", "P-2", "R-1")), from = nav.top)
        nav.back()
        assertTrue(nav.listHidden)
        // The paper closed: the list is back, and stays for the next paper opened.
        nav.close(nav.top)
        assertFalse(nav.listHidden)
        nav.push(paper("P-3"), from = nav.list)
        assertFalse(nav.listHidden)
    }

    @Test
    fun aListFromTheLeftStaysOnTheLeft() {
        val nav = nav(Panes.TWO, library, paper("P-1"))
        nav.push(Route.History("L-1", null, "根尖"), from = nav.list)
        assertEquals(Route.History("L-1", null, "根尖"), nav.list.route)
        assertEquals(paper("P-1"), nav.opened?.route)
        // The list's back leaves the paper open.
        nav.close(nav.list)
        nav.close(nav.list)
        assertEquals(Route.Shelf, nav.list.route)
        assertEquals(paper("P-1"), nav.opened?.route)
        nav.push(other, from = nav.list)
        assertEquals(listOf(Route.Shelf, other, paper("P-1")), nav.routes())
        // Closing what is open leaves the list.
        nav.close(nav.opened!!)
        assertNull(nav.opened)
        assertEquals(other, nav.list.route)
    }

    @Test
    fun aPdfStandsBesideItsConversationOnThreeScreens() {
        val nav = nav(Panes.THREE, library, talk)
        nav.open(OpenLink(library = "L-1", paper = "P-1", file = "R-1", page = 3, quote = "a"))
        assertTrue(nav.beside)
        // Another citation takes the place of the PDF beside, so back is to the conversation alone.
        nav.open(OpenLink(library = "L-1", paper = "P-1", file = "R-1", page = 5, quote = "b"))
        assertEquals(listOf(Route.Shelf, library, talk), nav.routes().dropLast(1))
        assertTrue(nav.beside)
        nav.back()
        assertFalse(nav.beside)
        assertEquals(talk, nav.opened?.route)
        // Two screens: the PDF goes over the conversation, and a second over the first.
        nav.panes = Panes.TWO
        nav.open(OpenLink(library = "L-1", paper = "P-1", file = "R-1", page = 3, quote = "a"))
        assertFalse(nav.beside)
        nav.open(OpenLink(library = "L-1", paper = "P-1", file = "R-1", page = 5, quote = "b"))
        assertEquals(5, nav.routes().size)
    }

    @Test
    fun aPdfOfAPaperStandsBesideItToo() {
        val nav = nav(Panes.THREE, library, paper("P-1"))
        nav.push(Route.Pdf(com.wisp.study.android.ui.PdfTarget("L-1", "P-1", "R-1")), from = nav.top)
        assertTrue(nav.beside)
        assertEquals(library, nav.list.route)
        // A list's own route on the left is never beside anything.
        nav.close(nav.top)
        assertFalse(nav.beside)
    }

    @Test
    fun aNoticeOpensTheListAndTheConversation() {
        val nav = nav(Panes.THREE, other, paper("P-9"))
        nav.reset(listOf(library, talk))
        assertEquals(library, nav.list.route)
        assertEquals(talk, nav.opened?.route)
    }

    @Test
    fun aQuoteFromAPdfOpensThePapersConversation() {
        val pdf = Route.Pdf(com.wisp.study.android.ui.PdfTarget("L-1", "P-1", "R-1"))
        val ask = Route.Assistant("L-1", "P-1", null, "题目 P-1")
        // One pane: the conversation goes over the PDF; from there back is to the PDF.
        var nav = nav(Panes.ONE, library, paper("P-1"), pdf)
        nav.talkOver(nav.top, ask)
        assertEquals(listOf(Route.Shelf, library, paper("P-1"), pdf, ask), nav.routes())
        // The PDF opened from the paper's conversation: it closes to show it, and the next quote finds it there.
        nav = nav(Panes.ONE, library, paper("P-1"), ask, pdf)
        nav.talkOver(nav.top, ask.copy(title = ""))
        assertEquals(listOf(Route.Shelf, library, paper("P-1"), ask), nav.routes())
        // Three panes: a new conversation goes under the PDF, which stays beside it; once there, nothing moves.
        nav = nav(Panes.THREE, library, paper("P-1"), pdf)
        nav.talkOver(nav.top, ask)
        assertEquals(listOf(Route.Shelf, library, paper("P-1"), ask, pdf), nav.routes())
        assertTrue(nav.beside)
        nav.talkOver(nav.top, ask)
        assertEquals(listOf(Route.Shelf, library, paper("P-1"), ask, pdf), nav.routes())
        // A conversation of another paper under the PDF is not this paper's.
        nav = nav(Panes.THREE, library, Route.Assistant("L-1", null, null, "根尖"), pdf)
        nav.talkOver(nav.top, ask)
        assertEquals(listOf(Route.Shelf, library, Route.Assistant("L-1", null, null, "根尖"), ask, pdf), nav.routes())
        // Two panes: the PDF stands alone on the right; the conversation goes over it.
        nav = nav(Panes.TWO, library, pdf)
        nav.talkOver(nav.top, ask)
        assertEquals(listOf(Route.Shelf, library, pdf, ask), nav.routes())
    }

    private fun pdf(paper: String, file: String = "") = Route.Pdf(com.wisp.study.android.ui.PdfTarget("L-1", paper, file, "题目 $paper"))

    @Test
    fun anotherPaperKeepsTheThreeColumns() {
        val nav = nav(Panes.THREE, library, paper("P-1"), pdf("P-1", "R-1"))
        nav.push(paper("P-2"), from = nav.list, pdf = true)
        assertEquals(listOf(Route.Shelf, library, paper("P-2"), pdf("P-2")), nav.routes())
        assertTrue(nav.beside)
        // One without a PDF has the room; the next one with a PDF stands in three again.
        nav.push(paper("P-3"), from = nav.list)
        assertEquals(listOf(Route.Shelf, library, paper("P-3")), nav.routes())
        nav.push(paper("P-4"), from = nav.list, pdf = true)
        assertEquals(listOf(Route.Shelf, library, paper("P-4"), pdf("P-4")), nav.routes())
        // The PDF closed by the person: the next paper brings none.
        nav.back()
        nav.push(paper("P-5"), from = nav.list, pdf = true)
        assertEquals(listOf(Route.Shelf, library, paper("P-5")), nav.routes())
        // Nor does it with two panes.
        val two = nav(Panes.TWO, library, paper("P-1"), pdf("P-1", "R-1"))
        two.push(paper("P-2"), from = two.list, pdf = true)
        assertEquals(listOf(Route.Shelf, library, paper("P-2")), two.routes())
    }

    @Test
    fun columnsFoldAwayUntilThePdfHasTheWidth() {
        val nav = nav(Panes.THREE, library, paper("P-1"), pdf("P-1", "R-1"))
        val read = nav.top
        nav.toggleUnder()
        assertEquals(listOf(library, read.route), nav.visible.map { it.route })
        nav.toggleList()
        assertTrue(nav.listHidden)
        // It stays folded for the next paper; the same paper's row brings its record back beside the PDF as it was read.
        nav.toggleList()
        nav.push(paper("P-2"), from = nav.list, pdf = true)
        assertTrue(nav.underHidden)
        val second = nav.top
        nav.push(paper("P-2"), from = nav.list, pdf = true)
        assertFalse(nav.underHidden)
        assertTrue(second === nav.top)
        assertEquals(listOf(Route.Shelf, library, paper("P-2"), pdf("P-2")), nav.routes())
        // One of the two always stays.
        nav.toggleUnder()
        nav.toggleSight()
        assertFalse(nav.underHidden)
        assertEquals(listOf(library, paper("P-2")), nav.visible.map { it.route })
        // Back is of what is seen, and nothing stays folded with nothing open.
        nav.back()
        assertNull(nav.opened)
        assertFalse(nav.sightHidden)
    }

    @Test
    fun aPdfOpenedByHandDoesNotFoldItsPaper() {
        val nav = nav(Panes.THREE, library, paper("P-1"), pdf("P-1", "R-1"))
        nav.toggleUnder()
        nav.push(paper("P-2"), from = nav.list)
        nav.push(pdf("P-2", "R-2"), from = nav.top)
        assertEquals(listOf(library, paper("P-2"), pdf("P-2", "R-2")), nav.visible.map { it.route })
    }

    @Test
    fun whatThePaperOpensLeavesThePdfBeside() {
        val ask = Route.Assistant("L-1", "P-1", null, "题目 P-1")
        val nav = nav(Panes.THREE, library, paper("P-1"), pdf("P-1", "R-1"))
        val read = nav.top
        nav.push(ask, from = nav.stack[2])
        assertEquals(listOf(Route.Shelf, library, paper("P-1"), ask), nav.routes().dropLast(1))
        assertTrue(read === nav.top)
        // The conversation's back is to the paper, the PDF still beside.
        nav.close(nav.stack[3])
        assertEquals(listOf(Route.Shelf, library, paper("P-1"), pdf("P-1", "R-1")), nav.routes())
        // A mark of the paper takes the place of the PDF, and shows it when it was put away.
        nav.toggleSight()
        nav.push(pdf("P-1", "R-2"), from = nav.stack[2])
        assertEquals(listOf(Route.Shelf, library, paper("P-1"), pdf("P-1", "R-2")), nav.routes())
        assertFalse(nav.sightHidden)
    }

    @Test
    fun aMarkInTheNotesKeepsTheThreeColumns() {
        val nav = nav(Panes.THREE, Route.Notes("L-1", null, "根尖"), paper("P-1"), pdf("P-1", "R-1"))
        nav.push(pdf("P-2", "R-2"), from = nav.list)
        assertEquals(listOf(paper("P-2"), pdf("P-2", "R-2")), nav.routes().takeLast(2))
        assertTrue(nav.beside)
    }
}
