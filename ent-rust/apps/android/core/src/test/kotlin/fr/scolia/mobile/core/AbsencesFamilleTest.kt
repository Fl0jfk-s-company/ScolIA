package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class AbsencesFamilleTest {
    @Test
    fun dernier_jour_vide_vaut_un_seul_jour() {
        val c = AbsencesFamille.corps("e1", "2026-03-02", "", "maladie", "  ")!!
        assertEquals("2026-03-02", c.finJour)
        assertNull(c.commentaire)
    }

    @Test
    fun saisie_incoherente_refusee() {
        assertEquals("Choisissez un motif.", AbsencesFamille.erreur("2026-03-02", "", "", ""))
        assertEquals("Le dernier jour ne peut pas précéder le premier.", AbsencesFamille.erreur("2026-03-02", "2026-03-01", "maladie", ""))
        assertNull(AbsencesFamille.corps("e1", "demain", "", "maladie", ""))
    }

    @Test
    fun seuls_les_episodes_a_justifier_recoivent_une_piece() {
        val l = listOf(EpisodeFamille("a", "2026-03-02", "2026-03-02", true), EpisodeFamille("b", "2026-03-03", "2026-03-03", false))
        assertEquals(listOf("a"), AbsencesFamille.aCompleter(l).map { it.id })
    }
}
