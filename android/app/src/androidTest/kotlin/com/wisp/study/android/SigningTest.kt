package com.wisp.study.android

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import androidx.test.platform.app.InstrumentationRegistry
import com.tom_roush.pdfbox.android.PDFBoxResourceLoader
import com.tom_roush.pdfbox.pdmodel.PDDocument
import com.tom_roush.pdfbox.pdmodel.PDPage
import com.tom_roush.pdfbox.pdmodel.common.PDRectangle
import com.wisp.study.remote.Ink
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test
import java.io.File

class SigningTest {
    @Test fun signingPreservesTheOriginalAndPlacesInkOnRotatedPages() = runBlocking {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        PDFBoxResourceLoader.init(context)
        val list = ReadingList(context)
        val source = File.createTempFile("unsigned", ".pdf", context.cacheDir)
        val ink = Ink(20, 10, ByteArray(200) { if (it < 100) (-1).toByte() else 0 })
        try {
            for (angle in listOf(0, 90, 180, 270)) {
                PDDocument().use { doc ->
                    doc.addPage(PDPage(PDRectangle(300f,400f)))
                    val page = PDPage(PDRectangle(300f,400f))
                    page.cropBox = PDRectangle(10f,20f,260f,360f)
                    page.rotation = angle
                    doc.addPage(page)
                    doc.save(source)
                }
                val before = source.readBytes()
                val existing = list.items.map { it.file }
                list.sign(source, "test.pdf", 1, .25f, .65f, .2f, ink)
                assertArrayEquals(before, source.readBytes())
                val added = list.items.single { it.file !in existing }
                try {
                    PdfRenderer(ParcelFileDescriptor.open(added.file, ParcelFileDescriptor.MODE_READ_ONLY)).use { renderer ->
                        assertEquals(2, renderer.pageCount)
                        renderer.openPage(1).use { page ->
                            val bitmap = Bitmap.createBitmap(page.width, page.height, Bitmap.Config.ARGB_8888)
                            bitmap.eraseColor(Color.WHITE)
                            page.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                            val x = (page.width*.25f).toInt()
                            val y = (page.height*.65f).toInt()
                            assertTrue("ink at $angle", Color.red(bitmap.getPixel(x, y-5)) < 32)
                            assertTrue("clear at $angle", Color.red(bitmap.getPixel(x, y+5)) > 220)
                        }
                    }
                } finally { list.remove(added) }
            }
        } finally { source.delete() }
    }
}
