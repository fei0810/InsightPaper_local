package com.wisp.study.remote

/**
 * Coverage of black ink on the displayed sheet. Only these bytes are saved or sent. [extract] is the computer's
 * `wisp_core::ink::taken`, step for step and number for number; why each is there is said there.
 */
class Ink(val width: Int, val height: Int, val mask: ByteArray) {
    init {
        require(width in 1..640 && height in 1..360 && mask.size == width * height && mask.any { it.toInt() != 0 })
    }

    fun pixels() = IntArray(mask.size) { mask[it].toInt() shl 24 }

    private class Box(var left: Int, var top: Int) {
        var right = 0
        var bottom = 0
        fun take(x: Int, y: Int) { left = minOf(left, x); top = minOf(top, y); right = maxOf(right, x+1); bottom = maxOf(bottom, y+1) }
    }

    companion object {
        private const val REACH = 12
        private const val LINE = 41

        /** The signature in a picture of [width] by [height] pixels, rows from the top. */
        fun extract(width: Int, height: Int, pixels: IntArray): Ink? {
            if (width <= 0 || height <= 0 || width*height != pixels.size) return null
            for (i in pixels.indices) {
                val c = pixels[i]
                pixels[i] = ((c shr 16 and 255)*30 + (c shr 8 and 255)*59 + (c and 255)*11)/100
            }
            val scale = minOf(1.0, 800.0/maxOf(width, height))
            val w = (width*scale).toInt().coerceAtLeast(1)
            val h = (height*scale).toInt().coerceAtLeast(1)
            val seen = missing(shrunk(pixels, width, 0.0, 0.0, width.toDouble(), height.toDouble(), w, h), w, h, REACH)
            val box = found(seen, w, h, maxOf(LINE, (0.35*pen(seen)).toInt())) ?: return null
            val left = ((box.left-8)/scale).coerceAtLeast(0.0)
            val top = ((box.top-8)/scale).coerceAtLeast(0.0)
            val right = ((box.right+8)/scale).coerceAtMost(width.toDouble())
            val bottom = ((box.bottom+8)/scale).coerceAtMost(height.toDouble())
            val fit = minOf(1.0, 640/(right-left), 360/(bottom-top))
            val across = ((right-left)*fit).toInt().coerceIn(1, 640)
            val down = ((bottom-top)*fit).toInt().coerceIn(1, 360)
            val ink = missing(shrunk(pixels, width, left, top, right, bottom, across, down), across, down, kotlin.math.ceil(REACH*fit/scale).toInt().coerceIn(REACH, 60))
            val dark = pen(ink)
            val edge = Box(across, down)
            for (i in ink.indices) {
                ink[i] = ((ink[i]-0.35*dark)/(0.4*dark)*255).toInt().coerceIn(0, 255)
                if (ink[i] > 76) edge.take(i%across, i/across)
            }
            val iw = edge.right-edge.left
            val ih = edge.bottom-edge.top
            if (iw <= 0 || ih <= 0) return null
            return Ink(iw, ih, ByteArray(iw*ih) { ink[(edge.top + it/iw)*across + edge.left + it%iw].toByte() })
        }

        /** The value with [part] of those over [least] at or under it. */
        private fun share(values: IntArray, part: Double, least: Int = -1): Int {
            val counts = IntArray(256)
            for (value in values) if (value > least) counts[value]++
            var left = (counts.sum()*part).toInt()
            for (value in counts.indices) if (counts[value] > 0) {
                if (left <= counts[value]) return value
                left -= counts[value]
            }
            return 255
        }

        private fun pen(ink: IntArray) = share(ink, 0.95, LINE)

        /** A piece of a picture at [w] by [h], each pixel the mean of what it stands for. */
        private fun shrunk(gray: IntArray, width: Int, left: Double, top: Double, right: Double, bottom: Double, w: Int, h: Int): IntArray {
            fun cuts(from: Double, to: Double, n: Int, most: Int) = Array(n) { i ->
                val step = (to-from)/n
                val a = Math.round(from + i*step).toInt().coerceAtMost(most-1)
                intArrayOf(a, Math.round(from + (i+1)*step).toInt().coerceIn(a+1, most))
            }
            val columns = cuts(left, right, w, width)
            val rows = cuts(top, bottom, h, gray.size/width)
            return IntArray(w*h) { at ->
                val (x0, x1) = columns[at%w]
                val (y0, y1) = rows[at/w]
                var sum = 0L
                for (y in y0 until y1) for (x in x0 until x1) sum += gray[y*width+x]
                (sum/((y1-y0).toLong()*(x1-x0))).toInt()
            }
        }

        /** The part of the paper's light missing at each pixel, of 255. */
        private fun missing(gray: IntArray, w: Int, h: Int, reach: Int): IntArray {
            val light = across(across(gray, w, reach, true), h, reach, true)
            val paper = across(across(light, w+2*reach, reach, false), h+2*reach, reach, false)
            val lit = share(paper, 0.95)
            return IntArray(gray.size) { val p = paper[it]; val g = gray[it]; if (p < 0.3*lit || g >= p) 0 else (p-g)*255/p }
        }

        /**
         * Along each row the brightest within [reach] (longer by [reach] at both ends), or the darkest of those (shorter
         * by as much), the rows written as columns.
         */
        private fun across(gray: IntArray, w: Int, reach: Int, light: Boolean): IntArray {
            val h = gray.size/w
            val window = 2*reach+1
            val pad = if (light) 2*reach else 0
            val out = IntArray((w + 2*pad + 1 - window)*h)
            val best = IntArray(w + 2*pad)
            for (y in 0 until h) {
                var first = 0
                var last = 0
                fun at(i: Int) = gray[y*w + (i-pad).coerceIn(0, w-1)]
                for (i in best.indices) {
                    val here = at(i)
                    while (last > first && (if (light) at(best[last-1]) <= here else at(best[last-1]) >= here)) last--
                    best[last++] = i
                    if (best[first] + window <= i) first++
                    if (i + 1 >= window) out[(i + 1 - window)*h + y] = at(best[first])
                }
            }
            return out
        }

        /** The box round every line in it, specks left out; null when there is too little to be a signature. */
        private fun found(ink: IntArray, w: Int, h: Int, line: Int): Box? {
            val seen = BooleanArray(ink.size)
            val piece = IntArray(ink.size)
            val box = Box(w, h)
            var all = 0
            for (start in ink.indices) {
                if (seen[start] || ink[start] <= line) continue
                seen[start] = true
                piece[0] = start
                var count = 1
                var next = 0
                while (next < count) {
                    val at = piece[next++]
                    for (y in maxOf(0, at/w-1)..minOf(h-1, at/w+1)) for (x in maxOf(0, at%w-1)..minOf(w-1, at%w+1)) {
                        val to = y*w+x
                        if (!seen[to] && ink[to] > line) { seen[to] = true; piece[count++] = to }
                    }
                }
                if (count < 12) continue
                all += count
                for (i in 0 until count) box.take(piece[i]%w, piece[i]/w)
            }
            return if (all > 24) box else null
        }
    }

    fun rect(w: Float, h: Float, x: Float, y: Float, fraction: Float): Stamp {
        val ratio = height.toFloat() / width
        val sw = minOf(w*fraction, h/ratio)
        val sh = sw*ratio
        return Stamp((x*w-sw/2).coerceIn(0f,maxOf(0f,w-sw)), (y*h-sh/2).coerceIn(0f,maxOf(0f,h-sh)), sw, sh)
    }
}

data class Stamp(val x: Float, val y: Float, val w: Float, val h: Float)
