package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** L'équipe de mon enfant (personnels, socle 6, P12). */
class EquipeEnfantTest {
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    @Test
    fun famille_et_eleve_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(EquipeEnfant.MODULE))
        assertTrue(Capacites.espacePour(me("eleve"), emptyList()).contient(EquipeEnfant.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("personnels.services.lire", "etablissement"))).contient(EquipeEnfant.MODULE))
    }

    @Test
    fun roles_en_clair_et_professeur_principal_en_tete() {
        val rogue = MembreEquipe("a", "M. Rogue", listOf(RaisonEquipe("titulaire", "Potions"), RaisonEquipe("titulaire", "Potions")))
        val pp = MembreEquipe("b", "Mme McGonagall", listOf(RaisonEquipe("titulaire", "Métamorphose"), RaisonEquipe("mission", "Professeur principal")))
        val remplacant = MembreEquipe("c", null, listOf(RaisonEquipe("suppleant", "Runes")))
        assertEquals("Potions", EquipeEnfant.roles(rogue))
        assertEquals("Métamorphose, Professeur principal", EquipeEnfant.roles(pp))
        assertEquals("Runes (remplacement)", EquipeEnfant.roles(remplacant))
        assertEquals("Membre de l'équipe", EquipeEnfant.nom(remplacant))
        assertEquals(listOf("b", "a", "c"), EquipeEnfant.trier(listOf(rogue, remplacant, pp)).map { it.agentId })
    }

    @Test
    fun contrat() = runTest {
        ContratModule.verifier("equipe_enfant", mapOf("equipe" to { c -> assertEquals(2, c.equipeDeLEleve("e1").membres.size) }))
    }
}
