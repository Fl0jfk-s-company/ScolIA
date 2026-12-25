package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals

class QuiAppelerTest {
    private fun n(libelle: String, mots: String) = NumeroTel(libelle, libelle, poste = "214", synonymes = mots)

    @Test
    fun rechercheSansAccentParMotAssocieEtAvecUneFaute() {
        val l = listOf(n("Vie scolaire", "CPE, absences"), n("Secrétariat", "certificat"), n("Infirmerie", "santé"))
        fun noms(q: String) = QuiAppeler.chercher(l, q).map { it.libelle }
        assertEquals(listOf("Secrétariat"), noms("secretariat"))
        assertEquals(listOf("Vie scolaire"), noms("absence"))
        assertEquals(listOf("Infirmerie"), noms("infirmrie"))
        assertEquals(emptyList(), noms("comptabilite"))
        assertEquals(3, noms("").size)
        assertEquals("tel:+33600", QuiAppeler.lienTel("+33 6 00"))
        assertEquals("tel:+3323500", QuiAppeler.lienTel("+33 (0)2 35 00"))
    }
}
