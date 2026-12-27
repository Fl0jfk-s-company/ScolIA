package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** « Autorisation de voyage » (famille) : décodage, requêtes émises, règles d'écran, droits, contrat. */
class EngagementVoyageTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val liste = """[
      {"sortie_id":"s2","participant_id":"p2","titre":"Musée","debut":"2026-11-10T08:00:00Z","fin":"2026-11-10T17:00:00Z","point_rendez_vous":null,"enfant_prenom":"Tom","decision":"accepte","signable":false},
      {"sortie_id":"s1","participant_id":"p1","titre":"Voyage à Rome","debut":"2027-02-28T23:00:00Z","fin":"2027-03-06T20:00:00Z","point_rendez_vous":"Parking du lycée","enfant_prenom":"Léa","decision":null,"signable":true}]"""

    @Test
    fun lecture_tri_et_phrases() = runTest {
        val s = FauxServeur(mapOf("GET /voyages-engagements" to ReponseHttp(200, liste)))
        val l = EngagementVoyageEcran.trier(client(s).engagementsVoyage())
        assertEquals(listOf("s1", "s2"), l.map { it.sortieId })  // à signer d'abord
        assertEquals("du 01/03/2027 au 06/03/2027", EngagementVoyageEcran.periode(l[0]))
        assertEquals("le 10/11/2026", EngagementVoyageEcran.periode(l[1]))
        assertEquals("Voyage à Rome · Léa", EngagementVoyageEcran.titre(l[0]))
        assertEquals("En attente de votre réponse", EngagementVoyageEcran.libelleDecision(l[0].decision))
        assertEquals("Autorisation donnée", EngagementVoyageEcran.libelleDecision(l[1].decision))
        assertEquals("Participation refusée", EngagementVoyageEcran.libelleDecision("refuse"))
    }

    @Test
    fun signer() = runTest {
        val s = FauxServeur(mapOf("POST /voyages/s1/engagement/p1/signer" to ReponseHttp(200, """{"etat":"accepte"}""")))
        val c = client(s)
        val e = EngagementVoyage("s1", "p1", "Voyage à Rome", "2027-03-01T06:00:00Z", "2027-03-06T20:00:00Z", null, "Léa", null, true)
        assertEquals("accepte", c.signerEngagementVoyage(e, "accepte", "k1").etat)
        assertEquals("""{"decision":"accepte"}""", s.recues.last().corps)
        assertEquals("engagement-voyage:s1:p1:accepte", EngagementVoyageEcran.intention(e, "accepte"))
        assertTrue(EngagementVoyageEcran.intention(e, "refuse").startsWith(EngagementVoyageEcran.famille(e)))
        assertEquals("Autorisation donnée.", EngagementVoyageEcran.phrase("accepte"))
        assertEquals("Participation refusée.", EngagementVoyageEcran.phrase("refuse"))
    }

    @Test
    fun accepter_une_sortie_a_prix_renvoie_le_prix_affiche_et_refuser_non() = runTest {
        val s = FauxServeur(mapOf("POST /voyages/s1/engagement/p1/signer" to ReponseHttp(200, """{"etat":"accepte"}""")))
        val c = client(s)
        val e = EngagementVoyage("s1", "p1", "Voyage à Rome", "2027-03-01T06:00:00Z", "2027-03-06T20:00:00Z", null, "Léa", null, true, "Rome", "3 fois", 45000)
        c.signerEngagementVoyage(e, "accepte", "k1")
        assertEquals("""{"decision":"accepte","prix_centimes":45000}""", s.recues.last().corps)
        c.signerEngagementVoyage(e, "refuse", "k2")
        assertEquals("""{"decision":"refuse"}""", s.recues.last().corps)
        assertEquals("Participation : 450,00 € par élève", EngagementVoyageEcran.libellePrix(e))
        assertEquals("engagement-voyage:s1:p1:accepte:45000", EngagementVoyageEcran.intention(e, "accepte"))
        assertEquals("engagement-voyage:s1:p1:refuse", EngagementVoyageEcran.intention(e, "refuse"))
        assertEquals("Paiement : 3 fois", EngagementVoyageEcran.libellePaiement(e))
        assertEquals("Voyage à Rome · Léa, du 01/03/2027 au 06/03/2027. Participation : 450,00 € par élève", EngagementVoyageEcran.resumeConfirmation(e))
    }

    @Test
    fun sans_prix_annonce_rien_n_est_affiche() {
        val e = EngagementVoyage("s1", "p1", "Sortie", "2027-03-01T06:00:00Z", "2027-03-01T16:00:00Z", null, "Léa", null, true)
        assertEquals(null, EngagementVoyageEcran.libellePrix(e))
        assertEquals(null, EngagementVoyageEcran.libellePaiement(e))
        assertEquals("Sortie · Léa, le 01/03/2027.", EngagementVoyageEcran.resumeConfirmation(e))
    }

    @Test
    fun opposition_pour_le_titulaire_seulement() = runTest {
        val s = FauxServeur(mapOf("POST /voyages/s1/engagement/p1/opposition" to ReponseHttp(204, "")))
        val e = EngagementVoyage("s1", "p1", "Sortie", "2027-03-01T06:00:00Z", "2027-03-01T16:00:00Z", null, "Léa", null, true)
        client(s).opposerEngagementVoyage(e, "k1")
        assertEquals("POST", s.recues.last().methode)
        assertTrue(EngagementVoyageEcran.peutOpposer(Profil.FAMILLE, e))
        assertFalse(EngagementVoyageEcran.peutOpposer(Profil.ELEVE, e))
        assertFalse(EngagementVoyageEcran.peutOpposer(Profil.FAMILLE, e.copy(signable = false)))
        assertTrue(EngagementVoyageEcran.intentionOpposition(e).startsWith(EngagementVoyageEcran.famille(e)))
    }

    @Test
    fun le_module_se_montre_aux_familles_et_aux_eleves_pas_au_personnel() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(EngagementVoyageEcran.MODULE))
        assertTrue(Capacites.espacePour(me("eleve"), emptyList()).contient(EngagementVoyageEcran.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(EngagementVoyageEcran.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "engagement_voyage",
            mapOf(
                "liste" to { c -> c.engagementsVoyage() },
                "signer" to { c -> c.signerEngagementVoyage(EngagementVoyage("s1", "p1", "V", "2027-03-01T06:00:00Z", "2027-03-02T06:00:00Z", null, "Léa"), "accepte") },
                "opposition" to { c -> c.opposerEngagementVoyage(EngagementVoyage("s1", "p1", "V", "2027-03-01T06:00:00Z", "2027-03-02T06:00:00Z", null, "Léa")) },
            ),
        )
    }
}
