package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class PdfPhotosTest {
    @Test
    fun unePageParPhoto() {
        val pdf = String(PdfPhotos.assembler(listOf(PdfPhotos.Photo(byteArrayOf(1, 2), 100, 200), PdfPhotos.Photo(byteArrayOf(3), 200, 100))), Charsets.ISO_8859_1)
        assertTrue(pdf.startsWith("%PDF-1.4"))
        assertTrue("/Count 2" in pdf)
        assertTrue("/MediaBox [0 0 595 1190]" in pdf)
        // Chaque entrée de la table pointe sur le début de son objet.
        val positions = Regex("(\\d{10}) 00000 n").findAll(pdf).map { it.groupValues[1].toInt() }.toList()
        assertEquals(8, positions.size)
        positions.forEachIndexed { i, p -> assertTrue(pdf.substring(p).startsWith("${i + 1} 0 obj")) }
    }
}
