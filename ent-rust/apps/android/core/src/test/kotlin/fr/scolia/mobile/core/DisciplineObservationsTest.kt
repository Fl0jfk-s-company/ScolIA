package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Observations de défense déposées depuis le mobile (famille ou élève destinataire) ; le serveur juge délai et droit. */
class DisciplineObservationsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val procedure = ProcedureFamille(
        id = "d1", numero = "D-7", etat = "Information envoyée", peutDeposer = true, finDelaiDefense = "2027-03-21",
        mesObservations = listOf(ObservationDeposee("o1", "ecrite", " Nous contestons. ", "2027-03-10T18:45:00Z")),
    )

    @Test
    fun corps_valide_selon_le_geste() {
        assertNull(DisciplineFamille.depotObservations("ecrite", "   "))
        assertNull(DisciplineFamille.depotObservations("orale", "Texte"))
        assertEquals(6, DisciplineFamille.longueurDepot("  Merci😀 "))
        assertNull(DisciplineFamille.depotObservations("ecrite", "a".repeat(DisciplineFamille.MAX_OBSERVATIONS + 1)))
        assertNull(DisciplineFamille.depotObservations("rendez_vous_demande", "a".repeat(DisciplineFamille.MAX_RENDEZ_VOUS + 1)))
        assertEquals(DepotObservationsBody("ecrite", "Texte"), DisciplineFamille.depotObservations("ecrite", "  Texte "))
        assertEquals(DepotObservationsBody("rendez_vous_demande", "Merci de nous recevoir"), DisciplineFamille.depotObservations("rendez_vous_demande", "Merci de nous recevoir"))
        assertEquals(2, DisciplineFamille.NATURES_DEPOT.size)
    }

    @Test
    fun delai_et_lignes_affiches() {
        assertEquals("Vous pouvez déposer vos observations jusqu'au 21/03/2027. L'établissement vérifie le délai au moment de l'envoi.", DisciplineFamille.delaiDefense(procedure))
        assertNull(DisciplineFamille.delaiDefense(procedure.copy(finDelaiDefense = null)))
        assertEquals("Déposé le 10/03/2027 à 19:45 · Mes observations écrites : Nous contestons.", DisciplineFamille.ligneObservation(procedure.mesObservations[0]))
        assertEquals("Votre message est déposé au dossier le 10/03/2027 à 19:45.", DisciplineFamille.infoDepot(procedure.mesObservations[0]))
        assertEquals("Votre message est déposé au dossier.", DisciplineFamille.infoDepot(ObservationDeposee("o2", "ecrite")))
        assertFalse(DisciplineFamille.MENTION_WEB.contains("observations"))
    }

    @Test
    fun depot_envoye_avec_cle_d_intention() = runTest {
        val s = FauxServeur(mapOf("POST /discipline/procedures/d1/observations" to ReponseHttp(201, """{"id":"o9","nature":"ecrite","par_la_famille":true,"texte":"Nous contestons.","tenue_le":"2027-03-10T18:45:00Z","cree_le":"2027-03-10T18:45:00Z"}""")))
        val b = DisciplineFamille.depotObservations("ecrite", "Nous contestons.")!!
        val o = client(s).deposerObservations("d1", b, "k1")
        assertEquals("o9", o.id)
        assertEquals("k1", s.recues.single().entetes["Idempotency-Key"])
        assertTrue(s.recues.single().corps!!.contains("\"nature\":\"ecrite\""))
        assertEquals(DisciplineFamille.intentionDeposer("d1", b), DisciplineFamille.intentionDeposer("d1", b))
        assertTrue(DisciplineFamille.intentionDeposer("d1", b) != DisciplineFamille.intentionDeposer("d2", b))
    }

    @Test
    fun refus_du_serveur_remonte_tel_quel() = runTest {
        val s = FauxServeur(mapOf("POST /discipline/procedures/d1/observations" to ReponseHttp(403, "Le délai de défense est écoulé.")))
        val b = DisciplineFamille.depotObservations("ecrite", "Trop tard")!!
        val e = runCatching { client(s).deposerObservations("d1", b, "k1") }.exceptionOrNull()
        assertTrue(e is ErreurApi.Interdit)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "discipline_famille",
            mapOf(
                "procedures" to { c ->
                    val l = c.proceduresFamille("00000000-0000-0000-0000-000000000003")
                    assertEquals(2, l.size)
                    assertTrue(l[0].peutDeposer)
                    assertEquals(1, l[0].mesObservations.size)
                    assertEquals("ecrite", l[0].mesObservations[0].nature)
                    assertFalse(l[1].peutDeposer)
                },
                "observations" to { c -> c.deposerObservations("00000000-0000-0000-0000-000000000030", DisciplineFamille.depotObservations("ecrite", "Texte")!!) },
            ),
        )
    }
}
