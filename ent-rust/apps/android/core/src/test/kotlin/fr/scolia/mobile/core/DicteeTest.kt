package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals

class DicteeTest {
    @Test
    fun le_texte_dicte_s_ajoute_a_la_suite() {
        assertEquals("Bonjour", Dictee.ajouter("", "Bonjour"))
        assertEquals("Bonjour à tous", Dictee.ajouter("Bonjour ", " à tous \n"))
        assertEquals("Bonjour", Dictee.ajouter("Bonjour", "   "))
        assertEquals("a b", Dictee.ajouter("a\n", "b"))
    }

    @Test
    fun apercu_partiel_ne_modifie_pas_la_base() {
        val base = "Bonjour"
        assertEquals("Bonjour la", Dictee.apercu(base, "la"))
        assertEquals("Bonjour", base)
    }

    @Test
    fun la_mention_dit_que_le_son_reste_sur_l_appareil() {
        kotlin.test.assertTrue(Dictee.MENTION.contains("n'est jamais envoyé"))
    }
}
