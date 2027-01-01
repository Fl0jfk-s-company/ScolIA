package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class PersonneConfianceTest {
    @Test
    fun rien_a_montrer_sans_proche_ni_acces() {
        val p = PersonnesConfiance(active = false, candidats = listOf(ProcheConfiance("u", "Mamie")), finProposee = "2027-07-04")
        assertTrue(Confiance.vide(p))
        assertFalse(Confiance.vide(p.copy(active = true)))
        // Un accès déjà donné reste visible même quand l'établissement ne propose plus la délégation.
        assertFalse(Confiance.vide(p.copy(delegations = listOf(AccesConfiance("d", "Mamie", "2027-07-04")))))
        assertEquals("Mamie a accès jusqu'au 04/07/2027", Confiance.libelleAcces(AccesConfiance("d", "Mamie", "2027-07-04")))
    }
}
