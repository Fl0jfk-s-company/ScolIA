package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.LocalDate
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Famille, procurations temporaires (socle 4, A5). */
class ProcurationsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private val jour = LocalDate.of(2027, 3, 1)
    private val saisie = SaisieProcuration("Ana", "Roy", "", "tante", "01/03/2027", "01/06/2027", setOf("remise"))

    @Test
    fun module_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(Procurations.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(Procurations.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(Procurations.MODULE))
    }

    @Test
    fun saisie_bornee_a_trois_mois_et_un_droit_au_moins() {
        val c = assertNotNull(Procurations.corps("e", saisie, jour))
        assertEquals("2027-06-01", c.au)
        assertNull(c.telephone)
        assertNull(Procurations.corps("e", saisie.copy(au = "02/06/2027"), jour))
        assertNull(Procurations.corps("e", saisie.copy(du = "28/02/2027"), jour))
        assertNull(Procurations.corps("e", saisie.copy(droits = emptySet()), jour))
        assertNull(Procurations.corps("e", saisie.copy(relation = " "), jour))
        assertFalse("remise" in Procurations.droitsProposables(false))
    }

    @Test
    fun relire_demander_revoquer() = runTest {
        val liste = """[{"id":"p1","eleve_id":"e","eleve_nom":"Léa Roy","nom":"Roy","prenom":"Ana","telephone":null,"relation":"tante","du":"2027-03-01","au":"2027-04-01","droits":["remise"],"statut":"active","refus_motif":null,"cree_le":"2027-03-01T08:00:00Z","interdiction":false,"fiches_proches":[]}]"""
        val s = FauxServeur(
            mapOf(
                "GET /famille/procurations" to ReponseHttp(200, liste),
                "POST /famille/procurations" to ReponseHttp(201, ""),
                "POST /famille/procurations/p1/revoquer" to ReponseHttp(204, ""),
            ),
        )
        assertTrue(Procurations.revocable(client(s).mesProcurations().single()))
        client(s).demanderProcuration(Procurations.corps("e", saisie, jour)!!, "k1")
        assertEquals("k1", s.recues.last().entetes["Idempotency-Key"])
        client(s).revoquerProcuration("p1")
        assertEquals("POST", s.recues.last().methode)
    }
}
