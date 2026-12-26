package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Prévention (migration 7010) : modules par profil et règles d'écran. Les fixtures sont décodées par le banc de contrat. */
class PreventionTest {
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    @Test
    fun modules_par_profil() {
        val parent = Capacites.espacePour(me("parent"), emptyList())
        assertTrue(parent.contient(MODULE_MA_PREVENTION) && !parent.contient(MODULE_PASSATIONS_PREVENTION))
        val prof = Capacites.espacePour(me("prof"), listOf(Droit("cahier.ecrire", "mes_classes")))
        assertTrue(prof.contient(MODULE_PASSATIONS_PREVENTION) && !prof.contient(MODULE_MA_PREVENTION))
    }

    @Test
    fun comptes_d_une_seance() {
        assertEquals(EtatSeancePreventionBody("faite", 20, 3, 1), Prevention.faite("20", " 3 ", "1"))
        assertNull(Prevention.faite("2", "3", "0"))
        assertNull(Prevention.faite("", "0", "0"))
        val c = CampagnePrevention("c")
        assertTrue(Prevention.aNoter(c, SeancePrevention("s", etat = "reportee")))
        assertTrue(!Prevention.aNoter(c.copy(close = true), SeancePrevention("s", etat = "prevue")))
    }
}
