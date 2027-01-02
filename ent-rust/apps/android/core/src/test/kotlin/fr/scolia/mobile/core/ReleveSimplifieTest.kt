package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals

class ReleveSimplifieTest {
    @Test
    fun `rien sur le paiement quand rien n'est du`() {
        val r = ReleveSimplifie(foyerId = "f", duCentimes = 0, commentPayer = "Par chèque.", contact = "01 02")
        assertEquals(listOf("Une question ? 01 02"), r.lignes())
        assertEquals(listOf("Par chèque."), r.copy(duCentimes = 100, contact = "").lignes())
    }
}
