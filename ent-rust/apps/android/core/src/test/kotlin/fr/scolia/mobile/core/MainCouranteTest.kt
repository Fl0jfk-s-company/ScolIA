package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull

/** Accueil, main courante (socle 14, lot AC6). */
class MainCouranteTest {
    @Test
    fun saisie_nettoyee_et_bornee() {
        assertNotNull(MainCourante.erreurTexte(" \n "))
        assertNotNull(MainCourante.erreurTexte("a".repeat(501)))
        assertNull(MainCourante.erreurTexte("Portail forcé"))
        val c = MainCourante.corps("incident", " Portail\nforcé ", setOf("police", "eleve"), "")
        assertEquals("Portail forcé", c.texte)
        assertEquals(listOf("eleve", "police"), c.personnes)
        assertNull(c.transmisA)
    }
}
