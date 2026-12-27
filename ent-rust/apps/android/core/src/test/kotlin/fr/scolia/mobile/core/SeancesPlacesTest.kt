package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class SeancesPlacesTest {
    private fun creneau(prises: Long = 0, passe: Boolean = false, annule: Boolean = false) =
        CreneauSeance("c1", "2027-01-05", "17:00:00", "18:00:00", null, 2, prises, annule, null, passe)

    @Test
    fun placesEtHoraire() {
        assertEquals("2 places", SeancesPlaces.places(creneau()))
        assertEquals("1 place", SeancesPlaces.places(creneau(prises = 1)))
        assertEquals("Complet (liste d'attente)", SeancesPlaces.places(creneau(prises = 3)))
        assertTrue(SeancesPlaces.quand(creneau()).endsWith("17h00–18h00"))
    }

    @Test
    fun inscriptionSeulementSiElleEstPermise() {
        val i = InscriptionSeance("i1", "c1", "e1", "Léa", "attente")
        val d = SeanceDetail(
            id = "s1", titre = "Atelier", statut = "ouverte", jePeuxInscrire = true,
            creneaux = listOf(creneau()), inscriptions = listOf(i),
        )
        assertFalse(SeancesPlaces.peutInscrire(d, creneau(), "e1"))
        assertTrue(SeancesPlaces.peutInscrire(d, creneau(), "e2"))
        assertFalse(SeancesPlaces.peutInscrire(d, creneau(passe = true), "e2"))
        assertFalse(SeancesPlaces.peutInscrire(d, creneau(annule = true), "e2"))
        assertTrue(SeancesPlaces.peutDesinscrire(d, i))
    }
}
