package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** « Je voudrais parler à quelqu'un » (socle 36, SO4), côté élève. */
class ParlerQuelquunTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val demandes = """[
      {"id":"d1","destinataire_type":"psy","pour_camarade":false,"le":"2026-12-10T09:00:00Z","prise_le":"2026-12-10T10:30:00Z","cloturee_le":null,
       "reponses":[{"le":"2026-12-10T11:00:00Z","texte":"Passe me voir jeudi."}],
       "rendez_vous":[{"id":"r1","debut":"2026-12-17T10:00:00Z","fin":"2026-12-17T10:30:00Z","etat":"propose"}]},
      {"id":"d2","destinataire_type":"cpe","pour_camarade":true,"le":"2026-12-12T08:00:00Z","prise_le":null,"cloturee_le":null,"reponses":[],"rendez_vous":[]}]"""

    @Test
    fun module_pour_l_eleve_qui_a_le_droit() {
        val droits = listOf(Droit("suivi.demande.emettre", "etablissement"))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), droits).contient(MODULE_PARLER))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_PARLER))
        assertFalse(Capacites.espacePour(me("parent"), droits).contient(MODULE_PARLER))
        assertFalse(Capacites.espacePour(me("prof"), droits).contient(MODULE_PARLER))
    }

    @Test
    fun lecture_des_demandes_statut_et_rendez_vous() = runTest {
        val s = FauxServeur(mapOf("GET /suivi/demandes/mes-demandes" to ReponseHttp(200, demandes)))
        val l = ParlerQuelquun.ordonner(client(s).mesDemandesSuivi())
        assertEquals(listOf("d2", "d1"), l.map { it.id })
        assertEquals("La vie scolaire (CPE) · pour un camarade", ParlerQuelquun.titre(l[0]))
        assertEquals("Envoyée, pas encore lue", ParlerQuelquun.statut(l[0]))
        assertEquals("Lue le 10/12/2026 à 11:30", ParlerQuelquun.statut(l[1]))
        val rdv = l[1].rendezVous.single()
        assertTrue(ParlerQuelquun.repondable(rdv))
        assertEquals("Rendez-vous le 17/12/2026 à 11:00 (à confirmer)", ParlerQuelquun.libelleRdv(rdv))
    }

    @Test
    fun aucun_motif_et_controles() {
        assertNull(ParlerQuelquun.erreur("psy", false, ""))
        assertEquals("Choisis l'adulte de confiance dans la liste.", ParlerQuelquun.erreur("adulte_confiance", false, ""))
        assertNull(ParlerQuelquun.erreur("adulte_confiance", true, "ok"))
        assertEquals("Le message est trop long.", ParlerQuelquun.erreur("psy", false, "a".repeat(5_001)))
        val c = ParlerQuelquun.corps("psy", "agent-1", false, "  ")
        assertNull(c.message)
        assertNull(c.destinataireAgentId, "l'adulte n'est joint que pour un adulte de confiance")
        assertEquals("agent-1", ParlerQuelquun.corps("adulte_confiance", "agent-1", true, " Salut ").destinataireAgentId)
        assertEquals("Salut", ParlerQuelquun.corps("adulte_confiance", "agent-1", true, " Salut ").message)
        assertFalse(ParlerQuelquun.destinatairesProposes(false).any { it.first == "adulte_confiance" })
        assertTrue(ParlerQuelquun.destinatairesProposes(true).any { it.first == "adulte_confiance" })
        assertEquals("15", ParlerQuelquun.URGENCE.first().first)
    }

    @Test
    fun envoi_de_la_demande_et_reponse_au_rendez_vous() = runTest {
        val s = FauxServeur(
            mapOf(
                "POST /suivi/demandes" to ReponseHttp(201, """{"id":"d9"}"""),
                "POST /suivi/rdv/r1/reponse" to ReponseHttp(204, ""),
            ),
        )
        val c = client(s)
        assertEquals("d9", c.faireDemandeSuivi(ParlerQuelquun.corps("psy", null, false, "Bonjour"), "k1").id)
        c.repondreRdvSuivi("r1", true, "k2")
        assertEquals(2, s.recues.size)
        assertTrue(s.recues[0].corps!!.contains("\"destinataire_type\":\"psy\""))
        assertTrue(s.recues[1].corps!!.contains("\"accepter\":true"))
    }
}
