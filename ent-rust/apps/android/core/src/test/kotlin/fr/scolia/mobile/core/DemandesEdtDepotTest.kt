package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull

class DemandesEdtDepotTest {
    private fun former(nature: String, debut: String = "", fin: String = "", salle: String? = null) =
        DemandesEdt.formerDepot(nature, "s1", "2027-03-01", debut, fin, salle, null, " ")

    @Test
    fun la_nature_decide_des_champs() {
        assertNotNull(former("salle").second, "salle non choisie")
        val (corps, erreur) = former("salle", salle = "l1")
        assertNull(erreur)
        assertNull(corps!!.nouveauJour, "le jour n'est pas envoyé pour une salle")
        assertNull(corps.raison)
        assertNotNull(former("deplacement", "10:00", "09:00").second)
        assertEquals("08:05:00", former("deplacement", "8h05", "9:00").first!!.heureDebut)
        assertNotNull(DemandesEdt.formerDepot("salle", null, "", "", "", "l1", null, "").second)
    }
}
