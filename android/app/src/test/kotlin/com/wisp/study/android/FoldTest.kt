package com.wisp.study.android

import com.wisp.study.android.ui.Crease
import com.wisp.study.android.ui.Folds
import com.wisp.study.android.ui.Nav
import com.wisp.study.android.ui.Panes
import com.wisp.study.android.ui.PdfTarget
import com.wisp.study.android.ui.Route
import com.wisp.study.android.ui.Spread
import com.wisp.study.android.ui.Stand
import com.wisp.study.android.ui.Standing
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * A screen that folds (docs/dev/design.md 132): where the panes meet, how many pages stand side by side in the reader,
 * the reader's place kept while they are set anew, and the layers of a phone half open on a table ([Folds], [Spread],
 * [Standing], [Nav.layered]).
 */
class FoldTest {
    private val library = Route.Library("L-1", "根尖")
    private val paper = Route.Paper("L-1", "P-1", "题目")
    private val talk = Route.Conversation("L-1", "C-1", null)
    private val pdf = Route.Pdf(PdfTarget("L-1", "P-1", "R-1"))

    /** A tri-fold all open, 3184 pixels wide, its hinges not quite at the thirds. */
    private val triFold = Folds(listOf(Crease(1008, 0, 1008, 2232, false), Crease(2096, 0, 2096, 2232, false)))

    /** A book-style phone half open on a table: 2076 by 2152, the fold across its middle. */
    private val onTable = Folds(listOf(Crease(0, 1076, 2076, 1076, true)))

    @Test
    fun panesMeetAtTheHinges() {
        // The list and what it opened: one screen and two.
        assertEquals(listOf(1008f, 2176f), triFold.shares(listOf(1f, 2f), 0f, 3184f))
        // The list, a paper and its PDF: a screen each.
        assertEquals(listOf(1008f, 1088f, 1088f), triFold.shares(listOf(1f, 1f, 1f), 0f, 3184f))
        // The list away, a conversation and its PDF over two screens.
        assertEquals(listOf(1008f, 2176f), triFold.shares(listOf(1f, 2f), 0f, 3184f))
        // One pane alone has the window, and a window that tells of no hinge keeps its weights.
        assertNull(triFold.shares(listOf(2f), 0f, 3184f))
        assertNull(Folds().shares(listOf(1f, 2f), 0f, 3184f))
        // Weights that do not count the screens (two panes over three screens as 1 and 1) stand as they are.
        assertNull(triFold.shares(listOf(1f, 1f), 0f, 3184f))
    }

    @Test
    fun aPaneSpansTheScreensBetweenItsHinges() {
        assertEquals(1, triFold.spanned(2096f, 3184f, 3184f, 3))
        assertEquals(2, triFold.spanned(1008f, 3184f, 3184f, 3))
        assertEquals(3, triFold.spanned(0f, 3184f, 3184f, 3))
        // No hinge told: by the pane's share of a window drawn in three panes, or in two.
        assertEquals(2, Folds().spanned(1061f, 3184f, 3184f, 3))
        assertEquals(3, Folds().spanned(0f, 3184f, 3184f, 3))
        assertEquals(2, Folds().spanned(0f, 2048f, 2048f, 2))
        assertEquals(1, Folds().spanned(0f, 1008f, 1008f, 1))
    }

    @Test
    fun onePageToEachScreenTheReaderSpans() {
        // Less than 700 dp: one page, whatever was chosen.
        assertEquals(1, Spread.across(353f, 1, Spread.ON, true))
        // Where the window has a fold it is on by itself: two over two screens, three over all three.
        assertEquals(2, Spread.across(707f, 2, Spread.BY_SCREEN, true))
        assertEquals(3, Spread.across(1061f, 3, Spread.BY_SCREEN, true))
        // A plain tablet: off until the person turns it on, and then never one.
        assertEquals(1, Spread.across(1280f, 3, Spread.BY_SCREEN, false))
        assertEquals(3, Spread.across(1280f, 3, Spread.ON, false))
        assertEquals(2, Spread.across(800f, 1, Spread.ON, false))
        // Turned off on a phone that folds.
        assertEquals(1, Spread.across(1061f, 3, Spread.OFF, true))
    }

    @Test
    fun aPageSetOnTheRightGoesBackToItself() {
        val standing = Standing()
        // The fourth page (from 0: 3), 120 points down, set two to a row: its row begins at the third.
        assertEquals(Stand(2, 120f), standing.turn(Stand(3, 120f), 2))
        // Back to one to a row with nothing scrolled: the fourth page again.
        assertEquals(Stand(3, 120f), standing.turn(Stand(2, 120f), 1))
        // Scrolled between, the way back is from where it was scrolled to.
        standing.turn(Stand(3, 120f), 2)
        assertEquals(Stand(4, 40f), standing.turn(Stand(4, 40f), 1))
        // Three to a row.
        assertEquals(Stand(3, 0f), Standing().turn(Stand(5, 0f), 3))
    }

    @Test
    fun aPhoneOnATableHasALineAcrossIt() {
        assertEquals(1076f, onTable.line)
        assertTrue(onTable.known)
        assertTrue(onTable.hinges.isEmpty())
        // Flat open the same fold is nothing to keep clear of; a tri-fold's hinges are not a line across.
        assertNull(Folds(listOf(Crease(0, 1076, 2076, 1076, false))).line)
        assertNull(triFold.line)
        // A screen from 300 to 2000 is crossed 776 down; one wholly above the fold, or only just touched, is not.
        assertEquals(776f, onTable.crosses(300f, 2000f, 250f))
        assertNull(onTable.crosses(100f, 1000f, 250f))
        assertNull(onTable.crosses(900f, 2000f, 250f))
        // The panes are layers by where the fold is under their top, whatever the keyboard leaves below it.
        assertEquals(776f, onTable.under(300f, 250f))
        assertNull(onTable.under(900f, 250f))
        assertNull(triFold.under(0f, 250f))
    }

    private fun layers(vararg routes: Route) = Nav().apply {
        panes = Panes.THREE
        layered = true
        routes.forEach { push(it, from = top) }
    }

    @Test
    fun layersHoldTwoOfTheThree() {
        // A paper over the list.
        val nav = layers(library, paper)
        assertTrue(nav.listShown)
        // Its PDF over it: the list gives its room up, and has it again when one of the two is put away.
        nav.push(pdf, from = nav.top)
        assertTrue(nav.beside)
        assertFalse(nav.listShown)
        nav.toggleSight()
        assertTrue(nav.listShown)
        nav.toggleSight()
        assertFalse(nav.listShown)
        // The list asked for where two layers stand: the PDF on top is put away for it.
        nav.toggleList()
        assertTrue(nav.listShown)
        assertTrue(nav.sightHidden)
        assertEquals(4, nav.stack.size)
        // Put away by the person it stays away.
        nav.toggleList()
        assertFalse(nav.listShown)
        assertTrue(nav.listHidden)
    }

    @Test
    fun aScreenThatPartsItselfHasBothHalves() {
        val screening = Route.Screening("L-1", "根尖")
        val nav = layers(library)
        nav.push(screening, from = nav.list)
        assertFalse(nav.listShown)
        assertFalse(nav.listHidden)
        // The list asked for by its sign stays beside this screen, and can be put away again.
        nav.toggleList()
        assertTrue(nav.listShown)
        nav.toggleList()
        assertFalse(nav.listShown)
        nav.toggleList()
        assertTrue(nav.listShown)
        // The next such screen opened has both halves again; a paper is not such a screen.
        nav.push(paper, from = nav.list)
        assertTrue(nav.listShown)
        nav.push(screening, from = nav.list)
        assertFalse(nav.listShown)
        // Not in layers: beside the list as ever.
        nav.layered = false
        assertTrue(nav.listShown)
    }

    @Test
    fun sideBySideTheListIsAsBefore() {
        val nav = Nav().apply { panes = Panes.THREE }
        nav.push(library, from = nav.top)
        nav.push(talk, from = nav.top)
        nav.push(pdf, from = nav.top)
        assertTrue(nav.beside)
        assertTrue(nav.listShown)
        nav.toggleList()
        assertFalse(nav.listShown)
        assertFalse(nav.sightHidden)
        nav.toggleList()
        assertTrue(nav.listShown)
    }
}
