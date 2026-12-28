package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.Instant
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** « Déclarer un accident » (socle 34). */
class AccidentEleveTest {
    private val midi = Instant.parse("2026-12-28T11:00:00Z")

    private fun erreur(eleve: String? = "e", jour: String = "28/12/2026", heure: String = "11:45", lieu: String = "Cour", circ: String = "Chute en courant") =
        AccidentEleve.erreur(eleve, jour, heure, lieu, circ, "", "", midi)

    @Test
    fun heure_de_paris_convertie_en_utc() {
        assertEquals("2026-12-28T10:45:00Z", AccidentEleve.instant("28/12/2026", "11:45"))
        assertEquals("2026-07-01T09:45:00Z", AccidentEleve.instant("01/07/2026", "11:45"))
        assertEquals("28/12/2026", AccidentEleve.jour(midi))
        assertEquals("12:00", AccidentEleve.heure(midi))
        assertNull(AccidentEleve.instant("31/02/2026", "11:45"))
        assertNull(AccidentEleve.instant("28/12/2026", "25:00"))
    }

    @Test
    fun saisie_bornee_comme_le_serveur() {
        assertNull(erreur())
        assertEquals("Choisissez l'élève.", erreur(eleve = null))
        assertEquals("La date de l'accident est dans le futur.", erreur(heure = "12:30"))
        assertEquals("Lieu : 2 à 120 caractères, sur une ligne.", erreur(lieu = "a"))
        assertEquals("Circonstances : 5 à 2000 caractères.", erreur(circ = "abc"))
    }

    @Test
    fun une_fiche_deja_recue_n_est_pas_une_erreur() = runTest {
        val corps = SaisieAccident("e", "2026-12-28T10:45:00Z", "Cour", "Chute", emptyList(), "", "en_classe", "", "a_faire")
        fun client(statut: Int, texte: String) =
            ApiClient(FauxServeur.BASE, FauxServeur(mapOf("POST /sante/accidents" to ReponseHttp(statut, texte))), jeton = { "jeton" })
        assertFalse(client(204, "").declarerAccident(corps, "k"))
        assertTrue(client(409, """{"erreur":{"code":"idempotence.non_rejouable","message":"déjà traitée","champs":[]}}""").declarerAccident(corps, "k"))
        assertFailsWith<ErreurApi.Refus> { client(409, """{"erreur":{"code":"idempotence.en_cours","message":"en cours","champs":[]}}""").declarerAccident(corps, "k") }
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "accident_eleve",
            mapOf(
                "eleves" to { c -> c.chercherEleves("Lina") },
                "declarer" to { c -> c.declarerAccident(SaisieAccident("e", "2026-12-28T10:45:00Z", "Cour", "Chute", emptyList(), "", "en_classe", "", "a_faire")) },
            ),
        )
    }
}
