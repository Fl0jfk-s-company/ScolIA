package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull

/** Accueil (socle 14, AC8) : l'appel d'un parent. */
class AppelParentTest {
    @Test
    fun saisie_et_corps() {
        assertNotNull(AppelParent.erreur("2027-03-08", "", "", "", "maladie", " ", ""))
        assertNotNull(AppelParent.erreur("2027-03-08", "2027-03-07", "", "", "maladie", "Mme Granger", ""))
        assertNotNull(AppelParent.erreur("2027-03-08", "", "10:00", "09:00", "maladie", "Mme Granger", ""))
        assertNull(AppelParent.corps("e", "2027-03-08", "", "", "", "", "Mme Granger", "", ""))
        val c = AppelParent.corps("e", "2027-03-08", "", "08:00", "", "maladie", " Mme Granger ", "", "")!!
        assertEquals("2027-03-08", c.finJour)
        assertEquals("08:00:00", c.debutHeure)
        assertEquals("Mme Granger", c.declarantNom)
        assertNull(c.declarantQualite)
    }

    @Test
    fun le_motif_systeme_n_est_pas_propose() {
        assertEquals(listOf("maladie"), AppelParent.motifsProposes(listOf(MotifAccueil("appel", "A"), MotifAccueil("maladie", "M"))).map { it.code })
    }
}
