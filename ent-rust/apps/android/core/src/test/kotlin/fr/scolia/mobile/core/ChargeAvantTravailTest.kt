package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertTrue

class ChargeAvantTravailTest {
    @Test
    fun ceQuiEstDejaPrevuEstDitAvantDEnvoyer() {
        assertTrue(FinSeance.libelleDejaPrevu(null).startsWith("Rien n'est encore prévu"))
        assertTrue(FinSeance.libelleDejaPrevu(ChargeJour("2027-01-12", 0, 0, 0, false)).startsWith("Rien"))
        val charge = FinSeance.libelleDejaPrevu(ChargeJour("2027-01-12", 90, 2, 1, true))
        assertTrue(charge.startsWith("Déjà prévu.") && charge.contains("12/01/2027") && charge.contains("chargée"), charge)
    }
}
