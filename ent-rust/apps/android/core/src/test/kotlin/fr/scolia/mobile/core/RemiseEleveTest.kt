package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Accueil et sûreté (socle 14, AC2) : remise d'un élève. */
class RemiseEleveTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private fun p(id: String, nom: String = "Granger") = PersonneRemise(id, nom, "Jean", "Père")

    @Test
    fun module_pour_qui_a_le_droit_de_remise_sur_l_etablissement() {
        assertTrue(Capacites.espacePour(me("accueil"), listOf(Droit("accueil.remise", "etablissement"))).contient(RemiseEleve.MODULE))
        assertFalse(Capacites.espacePour(me("accueil"), listOf(Droit("accueil.remise", "mes_classes"))).contient(RemiseEleve.MODULE))
        assertFalse(Capacites.espacePour(me("accueil"), listOf(Droit("accueil.visiteurs", "etablissement"))).contient(RemiseEleve.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(RemiseEleve.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(RemiseEleve.MODULE))
    }

    @Test
    fun jamais_de_remise_proposee_sans_personne_autorisee_ou_avec_interdiction_sans_cible() {
        assertTrue(RemiseEleve.remisePossible(PersonnesPourRemise("e", "2027-03-08", listOf(p("1")))))
        assertFalse(RemiseEleve.remisePossible(PersonnesPourRemise("e", "2027-03-08", emptyList(), listOf(p("2")))))
        assertFalse(RemiseEleve.remisePossible(PersonnesPourRemise("e", "2027-03-08", listOf(p("1")), emptyList(), true)))
        assertEquals(RemiseEleve.MESSAGE_SANS_CIBLE, RemiseEleve.messageBlocage(PersonnesPourRemise("e", "j", listOf(p("1")), emptyList(), true)))
        assertEquals(RemiseEleve.MESSAGE_AUCUNE, RemiseEleve.messageBlocage(PersonnesPourRemise("e", "j")))
        assertNull(RemiseEleve.messageBlocage(PersonnesPourRemise("e", "j", listOf(p("1")))))
    }

    @Test
    fun corps_exige_personne_motif_de_la_liste_et_piece_vue() {
        assertNull(RemiseEleve.corps("e", null, "rendez_vous", true))
        assertNull(RemiseEleve.corps("e", "p", "inconnu", true))
        assertNull(RemiseEleve.corps("e", "p", "rendez_vous", false))
        assertEquals(RemiseEleveBody("e", "p", "rendez_vous", true), RemiseEleve.corps("e", "p", "rendez_vous", true))
    }

    @Test
    fun remettre_envoie_le_corps_et_la_cle_et_un_refus_est_une_erreur() = runTest {
        val ok = """{"id":"r1","eleve_id":"e","personne_id":"p","issue":"remis","verdict":"autorisee","relation":"Père","motif":"autre","a":"2027-03-08T14:30:00.5Z"}"""
        val s = FauxServeur(mapOf("POST /accueil/remises" to ReponseHttp(201, ok)))
        client(s).remettreEleve(RemiseEleveBody("e", "p", "autre", true), "k1")
        assertEquals("k1", s.recues.single().entetes["Idempotency-Key"])
        val refus = FauxServeur(mapOf("POST /accueil/remises" to ReponseHttp(403, "remise refusée : ne pas remettre l'élève à cette personne, prévenir la direction")))
        assertTrue(runCatching { client(refus).remettreEleve(RemiseEleveBody("e", "p", "autre", true)) }.isFailure)
    }

    @Test
    fun sortie_anticipee_annoncee_apres_la_remise() {
        assertTrue(RemiseEleve.infoRemise("Léa", p("1"), "rendez_vous").contains("sortie anticipée"))
        assertFalse(RemiseEleve.infoRemise("Léa", p("1"), "fin_de_journee").contains("sortie anticipée"))
        assertTrue(RemiseEleve.intention(RemiseEleveBody("e", "p", "autre", true)) != RemiseEleve.intention(RemiseEleveBody("e", "p", "rendez_vous", true)))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "remise_eleve",
            mapOf(
                "personnes_autorisees" to { c -> c.personnesPourRemise("00000000-0000-0000-0000-000000000007") },
                "remettre" to { c -> c.remettreEleve(RemiseEleveBody("00000000-0000-0000-0000-000000000007", "00000000-0000-0000-0000-000000000015", "sortie_anticipee", true)) },
            ),
        )
    }
}
