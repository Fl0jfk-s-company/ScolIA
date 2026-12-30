package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class DeclarationFamilleTest {
    @Test
    fun laPeriodeEtLeMotifSontExigesEtLaFinVideVautLeDebut() {
        assertNull(DeclarationFamille.corps("e", "2027-01-05", "", "", ""))
        assertNull(DeclarationFamille.corps("e", "2027-01-05", "2027-01-04", "maladie", ""))
        val b = DeclarationFamille.corps("e", "2027-01-05", "", "maladie", "  ")!!
        assertEquals("2027-01-05", b.finJour)
        assertNull(b.commentaire)
        assertEquals(listOf("maladie"), DeclarationFamille.motifsProposes(listOf(MotifAccueil("appel", "Appel"), MotifAccueil("maladie", "Maladie"))).map { it.code })
    }
}
