package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** « Sorties : autorisations » (socle 42, famille) : décodage, requêtes émises, règles d'écran, droits, contrat. */
class SortiesAutorisationTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private fun eng(sortie: String, part: String, debut: String, decision: String? = null, signable: Boolean = true, prenom: String = "Léa") =
        EngagementSortie(sortie, part, "Musée", debut, "2026-10-15T15:00:00Z", "Cour", prenom, decision, signable)

    @Test
    fun liste_lecture_signature_et_opposition() = runTest {
        val s = FauxServeur(mapOf(
            "GET /voyages-engagements" to ReponseHttp(200, """[
              {"sortie_id":"s2","participant_id":"p2","titre":"Théâtre","debut":"2026-11-20T08:00:00Z","fin":"2026-11-20T16:00:00Z","point_rendez_vous":null,"enfant_prenom":"Léa","decision":"accepte","signable":false},
              {"sortie_id":"s1","participant_id":"p 1","titre":"Musée","debut":"2026-10-15T07:30:00Z","fin":"2026-10-15T15:00:00Z","point_rendez_vous":"Cour du collège","enfant_prenom":"Adam","decision":null,"signable":true},
              {"sortie_id":"s3","participant_id":"p3","titre":"Cinéma","debut":"2026-09-30T08:00:00Z","fin":"2026-09-30T12:00:00Z","enfant_prenom":"Léa","decision":null,"signable":false}]"""),
            "GET /voyages/s1/engagement/p%201" to ReponseHttp(200, """{"sortie_id":"s1","participant_id":"p 1","titre":"Musée","debut":"2026-10-15T07:30:00Z","fin":"2026-10-15T15:00:00Z","enfant_prenom":"Adam","decision":null,"signable":true}"""),
            "POST /voyages/s1/engagement/p%201/signer" to ReponseHttp(200, """{"etat":"remplie"}"""),
            "POST /voyages/s1/engagement/p%201/opposition" to ReponseHttp(204, ""),
        ))
        val c = client(s)
        val l = SortiesAutorisation.ordonner(c.engagementsSorties())
        // À signer d'abord ; puis, parmi les autres, par date de départ.
        assertEquals(listOf("s1", "s3", "s2"), l.map { it.sortieId })
        assertEquals(1, SortiesAutorisation.nombreASigner(l))
        assertEquals("À signer", SortiesAutorisation.libelleDecision(l[0]))
        assertEquals("En attente de l'établissement", SortiesAutorisation.libelleDecision(l[1]))
        assertEquals("Accepté", SortiesAutorisation.libelleDecision(l[2]))
        assertEquals("Musée — Adam", SortiesAutorisation.titre(l[0]))
        assertEquals(listOf("15/10/2026 de 09:30 à 17:00", "Rendez-vous : Cour du collège"), SortiesAutorisation.lignes(l[0]))
        assertEquals("s1", c.lireEngagementSortie(l[0]).sortieId)
        assertEquals("remplie", c.signerEngagementSortie(l[0], SortiesAutorisation.ACCEPTER, "k1").etat)
        assertEquals("""{"decision":"accepte"}""", s.recues.last().corps)
        c.opposerEngagementSortie(l[0], "k2")
        assertEquals("POST", s.recues.last().methode)
        assertTrue(s.recues.last().url.endsWith("/voyages/s1/engagement/p%201/opposition"))
        assertEquals("sortie-autorisation-accepte:s1:p 1", SortiesAutorisation.intention("accepte", l[0]))
    }

    @Test
    fun etats_et_textes_de_confirmation() {
        val e = eng("s1", "p1", "2026-10-15T07:30:00Z")
        assertTrue(SortiesAutorisation.aSigner(e))
        assertFalse(SortiesAutorisation.aSigner(e.copy(decision = "refuse")))
        assertFalse(SortiesAutorisation.aSigner(e.copy(signable = false)))
        assertEquals("Refusé", SortiesAutorisation.libelleDecision(e.copy(decision = "refuse", signable = false)))
        assertTrue(SortiesAutorisation.questionSignature(e, SortiesAutorisation.ACCEPTER).startsWith("Vous autorisez Léa à participer à « Musée »"))
        assertTrue(SortiesAutorisation.questionSignature(e, SortiesAutorisation.REFUSER).startsWith("Vous refusez Léa"))
        assertEquals(SortiesAutorisation.ACCEPTE, SortiesAutorisation.messageSucces("accepte"))
        assertEquals(SortiesAutorisation.REFUSE, SortiesAutorisation.messageSucces("refuse"))
        // Rien dans l'appli ne laisse deviner la décision de l'autre responsable.
        assertFalse(SortiesAutorisation.NOTE_OPPOSITION.contains("a refusé"))
    }

    @Test
    fun le_prix_affiche_accompagne_l_accord() = runTest {
        val s = FauxServeur(mapOf("POST /voyages/s1/engagement/p1/signer" to ReponseHttp(200, """{"etat":"remplie"}""")))
        val e = eng("s1", "p1", "2026-10-15T07:30:00Z").copy(destinationLibelle = "Paris", prixCentimes = 12_000, paiementModalites = "En trois fois")
        assertEquals("Participation : ${FacturesFamille.euros(12_000)} par élève", SortiesAutorisation.prix(e))
        assertEquals(5, SortiesAutorisation.lignes(e).size)
        assertTrue(SortiesAutorisation.questionSignature(e, SortiesAutorisation.ACCEPTER).contains("Participation"))
        assertFalse(SortiesAutorisation.questionSignature(e, SortiesAutorisation.REFUSER).contains("Participation"))
        client(s).signerEngagementSortie(e, SortiesAutorisation.ACCEPTER)
        assertEquals("""{"decision":"accepte","prix_centimes":12000}""", s.recues.last().corps)
        client(s).signerEngagementSortie(e, SortiesAutorisation.REFUSER)
        assertEquals("""{"decision":"refuse"}""", s.recues.last().corps)
        assertEquals("sortie-autorisation-accepte:s1:p1:12000", SortiesAutorisation.intention("accepte", e))
        assertEquals("sortie-autorisation-refuse:s1:p1", SortiesAutorisation.intention("refuse", e))
    }

    @Test
    fun le_module_se_montre_aux_familles_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(SortiesAutorisation.MODULE))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(SortiesAutorisation.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(SortiesAutorisation.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        val e = eng("s1", "p1", "2026-10-15T07:30:00Z")
        ContratModule.verifier(
            "sorties_autorisation",
            mapOf(
                "liste" to { c -> c.engagementsSorties() },
                "lire" to { c -> c.lireEngagementSortie(e) },
                "signer" to { c -> c.signerEngagementSortie(e, SortiesAutorisation.ACCEPTER) },
                "opposition" to { c -> c.opposerEngagementSortie(e) },
            ),
        )
    }
}
