package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals

class DicteeTest {
    @Test
    fun la_dictee_s_ajoute_sans_depasser() {
        assertEquals("Bonjour", Dictee.ajouter("", " Bonjour ", 100))
        assertEquals("Bonjour à tous", Dictee.ajouter("Bonjour ", "à tous", 100))
        assertEquals("abc", Dictee.ajouter("abc", "  ", 100))
        assertEquals("abc d", Dictee.ajouter("abc", "def", 5))
    }
}
