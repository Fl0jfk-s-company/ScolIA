package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class AccueilJourTest {
    private val rdv = Attendu("14:00:00", libelle = "Rendez-vous", hote = "Mme Martin", attendus = listOf("M. Durand"), rdvId = "r1")

    @Test
    fun unRendezVousAttendu() {
        assertEquals("M. Durand", AccueilMobile.titre(rdv))
        assertEquals("14:00 · Rendez-vous · pour Mme Martin", AccueilMobile.detail(rdv))
        assertTrue(AccueilMobile.peutNoter(rdv))
        val arrive = rdv.copy(arrivee = "13:55:00")
        assertEquals("Arrivé à 13:55", AccueilMobile.etat(arrive))
        assertFalse(AccueilMobile.peutNoter(arrive))
        assertFalse(AccueilMobile.peutNoter(rdv.copy(annule = true)))
    }
}
