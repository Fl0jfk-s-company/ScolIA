package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Mes liens à confirmer (famille) : décodage, libellés, tri, corps envoyé, droits d'affichage, contrat. */
class LiensEnAttenteTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, if (role == "eleve") "el1" else null, 1, "complete", "passkey", "mobile", false)

    private fun l(id: String, prenom: String, initiale: String, lien: String, le: String = "2026-12-20T10:00:00Z") = LienEnAttente(id, prenom, initiale, lien, le)

    @Test
    fun libelle_complet_et_degrade() {
        assertEquals("Vous êtes déclaré(e) responsable de Léa M. (mère)", LiensEnAttente.libelle(l("1", "Léa", "M", "mère")))
        assertEquals("Vous êtes déclaré(e) responsable de Léa M. (mère)", LiensEnAttente.libelle(l("1", "Léa", "m.", "mère")))
        assertEquals("Vous êtes déclaré(e) responsable de Léa", LiensEnAttente.libelle(l("1", "Léa", "", "")))
        assertEquals("Vous êtes déclaré(e) responsable de un élève", LiensEnAttente.libelle(l("1", "", "", "")))
        assertEquals("Confirmer : Vous êtes déclaré(e) responsable de Léa", LiensEnAttente.libelleBouton("Confirmer", l("1", "Léa", "", "")))
    }

    @Test
    fun tri_par_anciennete_puis_prenom() {
        val v = listOf(l("c", "Zoé", "", "", "2026-12-22T00:00:00Z"), l("b", "Tom", "", "", "2026-12-20T00:00:00Z"), l("a", "Léa", "", "", "2026-12-20T00:00:00Z"))
        assertEquals(listOf("a", "b", "c"), LiensEnAttente.trier(v).map { it.id })
    }

    @Test
    fun repondre_envoie_le_bon_corps() = runTest {
        val s = FauxServeur(mapOf("POST /dossier/mes-liens-en-attente/l1/reponse" to ReponseHttp(204, "")))
        client(s).repondreLienEnAttente("l1", true, "k1")
        assertEquals("""{"accepter":true}""", s.recues.last().corps)
        client(s).repondreLienEnAttente("l1", false, "k2")
        assertEquals("""{"accepter":false}""", s.recues.last().corps)
        assertTrue(LiensEnAttente.messageIssue(true).startsWith("Lien confirmé"))
        assertTrue(LiensEnAttente.messageIssue(false).startsWith("Demande refusée"))
        assertTrue(LiensEnAttente.intention("l1", true).startsWith(LiensEnAttente.FAMILLE_INTENTION))
        assertFalse(LiensEnAttente.intention("l1", true) == LiensEnAttente.intention("l1", false))
    }

    @Test
    fun le_module_se_montre_aux_familles_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(LiensEnAttente.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(LiensEnAttente.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(LiensEnAttente.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "liens_en_attente",
            mapOf(
                "liste" to { c -> c.mesLiensEnAttente() },
                "reponse" to { c -> c.repondreLienEnAttente("l1", true) },
            ),
        )
    }
}
