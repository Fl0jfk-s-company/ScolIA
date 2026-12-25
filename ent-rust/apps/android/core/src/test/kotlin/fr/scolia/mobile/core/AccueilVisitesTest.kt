package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class AccueilVisitesTest {
    private fun e(id: String, jour: String, statut: String = "ouverte") = EditionPo(id, statut, "Portes ouvertes", jour)

    @Test
    fun editionDuJourOuProchaineSinonDerniere() {
        val l = listOf(e("a", "2027-01-10"), e("b", "2027-03-01"), e("c", "2027-02-01", "brouillon"))
        assertEquals("b", AccueilVisites.editionCourante(l, "2027-02-15")?.id)
        assertEquals("b", AccueilVisites.editionCourante(l, "2027-04-01")?.id)
        assertNull(AccueilVisites.editionCourante(listOf(e("x", "2027-01-01", "archivee")), "2027-01-01"))
    }

    @Test
    fun pointage() {
        val v = VisiteurPo("1", "Durand", statut = "inscrit")
        assertEquals("venu", AccueilVisites.gestePointage(v))
        assertEquals("inscrit", AccueilVisites.gestePointage(v.copy(statut = "venu")))
        assertNull(AccueilVisites.gestePointage(v.copy(statut = "annule")))
        assertEquals("lundi 4 janvier à 10h00", AccueilVisites.moment("2027-01-04T09:00:00Z"))
    }
}
