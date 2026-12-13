package com.wisp.study.android.ui

import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * A fold of the screen as the window has it (`androidx.window`'s `FoldingFeature`), in the window's pixels. [halfOpen]
 * is the feature's own state: the two sides stand at an angle.
 */
data class Crease(val left: Int, val top: Int, val right: Int, val bottom: Int, val halfOpen: Boolean) {
    /** It runs from the top of the window to its bottom: screens stand side by side at it. */
    val upright: Boolean get() = bottom - top >= right - left
}

/**
 * How the window stands on a screen that folds (design.md 132: what can stand beside a fold is not drawn across it).
 * A phone that tells nothing of its folds (a tablet, a phone whose maker gives no `androidx.window` extension) has
 * none here, and everything goes by the window's width as before.
 */
class Folds(creases: List<Crease> = emptyList()) {
    /** The window has a fold: 并排下一页 is on by itself there. */
    val known: Boolean = creases.isNotEmpty()

    /** Where the folds that run from top to bottom stand across the window, from the left. */
    val hinges: List<Float> = creases.filter { it.upright }.map { (it.left + it.right) / 2f }.sorted()

    /**
     * Where the fold of a phone half open on a table runs across the window (one half standing, one lying): two layers
     * meet there, what is looked at above and what is touched below. Null flat open, closed, or folded the other way.
     */
    val line: Float? = creases.firstOrNull { !it.upright && it.halfOpen }?.let { (it.top + it.bottom) / 2f }

    /**
     * How wide each pane of a row is, in pixels, when the panes are to meet at the hinges: [weights] are the screens
     * each pane spans (as `PaneRow` weighs them), the row is [width] wide and begins [left] from the window's edge.
     * Null when the hinges do not part the row into as many screens as the weights count: then the weights stand.
     */
    fun shares(weights: List<Float>, left: Float, width: Float): List<Float>? {
        val inside = hinges.map { it - left }.filter { it > 1f && it < width - 1f }
        val screens = (listOf(0f) + inside + listOf(width)).zipWithNext { a, b -> b - a }
        val spans = weights.map { it.roundToInt() }
        if (weights.size < 2 || spans.any { it < 1 } || spans.sum() != screens.size) return null
        var at = 0
        return spans.map { span -> screens.subList(at, at + span).sum().also { at += span } }
    }

    /**
     * How many screens a pane spans that stands from [left] to [right] in the window: by the hinges inside it, or,
     * where the window tells of none, by its share of a window [window] wide that is drawn in [panes] panes (the
     * panes are the screens of a tri-fold, `Panes`).
     */
    fun spanned(left: Float, right: Float, window: Float, panes: Int): Int {
        if (hinges.isNotEmpty()) return 1 + hinges.count { it > left + 8f && it < right - 8f }
        if (window <= 0f || panes <= 0) return 1
        return ((right - left) / (window / panes)).roundToInt().coerceAtLeast(1)
    }

    /** How far under [top] (in the window) the fold of a phone on a table runs, when it is [margin] or more under it. */
    fun under(top: Float, margin: Float): Float? = line?.takeIf { it - top > margin }?.let { it - top }

    /** How far down a screen from [top] to [bottom] (in the window) the fold of a phone on a table crosses it. */
    fun crosses(top: Float, bottom: Float, margin: Float): Float? = line?.takeIf { it - top > margin && bottom - it > margin }?.let { it - top }
}

/**
 * 并排下一页: how many pages stand side by side in the reader, the page and the next beside it (design.md 132). One to
 * each screen the reader's pane spans, so that no page is drawn across a hinge: two over two screens, three over all
 * three of a tri-fold; one where the pane has less than [ROOM] dp.
 */
object Spread {
    /** The least width pages are set side by side at: each is then as wide as a small phone. */
    const val ROOM = 700f

    /** What the person chose in the reader's menu: by the screen (on where the window has a fold), off, on. */
    const val BY_SCREEN = -1
    const val OFF = 0
    const val ON = 1

    fun on(choice: Int, folds: Boolean): Boolean = choice == ON || (choice == BY_SCREEN && folds)

    fun across(widthDp: Float, screens: Int, choice: Int, folds: Boolean): Int =
        if (widthDp < ROOM || !on(choice, folds)) 1 else screens.coerceIn(2, 3)
}

/**
 * Where the reader stands: the page (from 0) at the left of the row at the top of the view, and how far down it the
 * top of the view is, in the page's points, so it is the same line at any width and with any number of pages across.
 */
data class Stand(val page: Int, val down: Float)

/**
 * The reader's place kept when its pages are set anew: fitted to another width, or more or fewer of them across.
 * Of pages side by side the place is the left one's, so a page that came to stand on the right would be left for the
 * one before it on the way back: changed back with nothing scrolled between, the reader stands where it stood ([turn]).
 */
class Standing {
    private var turned: Pair<Stand, Stand>? = null

    /** The place to go to with [across] pages to a row, read at [now] in the arrangement that is being left. */
    fun turn(now: Stand, across: Int): Stand {
        val before = turned?.takeIf { (_, at) -> at.page == now.page && abs(at.down - now.down) < 2f }?.first ?: now
        val at = Stand(before.page - before.page % across.coerceAtLeast(1), before.down)
        turned = before to at
        return at
    }
}
