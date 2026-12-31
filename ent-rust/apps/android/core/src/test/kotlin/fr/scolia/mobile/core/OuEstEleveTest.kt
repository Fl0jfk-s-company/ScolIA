package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals

class OuEstEleveTest {
    @Test
    fun `les phrases ne disent jamais pourquoi`() {
        assertEquals("Information indisponible.", OuEstEleve.phrase(Maintenant("indisponible")))
        assertEquals(
            "En Potions (4B), de 08:00 à 09:00.",
            OuEstEleve.phrase(Maintenant("en_cours", "Potions", "4B", "08:00:00", "09:00:00")),
        )
    }

    @Test
    fun `les eleves sans cours sont groupes par heure sans doublon`() {
        fun e(n: String, d: String, f: String) = EleveSansCours("x", n, "4B", d, f)
        val g = OuEstEleve.plages(listOf(e("Potter", "10:00:00", "11:00:00"), e("Weasley", "08:00:00", "09:00:00"), e("Potter", "10:00:00", "11:00:00")))
        assertEquals("08:00 – 09:00 (1 élève)", g[0].first)
        assertEquals(listOf("Potter · 4B"), g[1].second)
    }
}
