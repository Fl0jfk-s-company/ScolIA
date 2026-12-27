package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Réunion des parents, AST préparée (famille), état « bloqué » et pièce d'identité vue (encadrement). */
class VoyagesTerrainTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun la_reunion_des_parents_se_lit_avec_la_mention_de_date_modifiee() {
        assertNull(EspaceFamilleSortie.libelleReunion(null))
        assertEquals(
            "Réunion d'information des parents : 14/01/2027 à 18:30 · Salle 3",
            EspaceFamilleSortie.libelleReunion(ReunionFamille("2027-01-14T17:30:00Z", "Salle 3", false)),
        )
        assertTrue(EspaceFamilleSortie.libelleReunion(ReunionFamille("2027-01-14T17:30:00Z", "Salle 3", true))!!.endsWith(" (date modifiée)"))
    }

    @Test
    fun l_ast_se_telecharge_en_octets_sur_la_route_famille() = runTest {
        val pdf = "%PDF-1.7".toByteArray()
        val s = FauxServeur(mapOf("GET /voyages/famille/s1/participants/p1/ast" to ReponseHttp(200, "", pdf)))
        assertContentEquals(pdf, client(s).astEnfantSortie("s1", "p1"))
    }

    @Test
    fun la_piece_vue_n_envoie_que_le_type_sans_copie() = runTest {
        val s = FauxServeur(mapOf("POST /voyages/s1/participants/p1/pieces-vues" to ReponseHttp(201, """{"copie_autorisee":false,"pieces":[]}""")))
        client(s).noterPieceVue("s1", "p1", "cni")
        assertEquals("""{"type_piece":"cni"}""", s.recues.last().corps)
        val e = EleveDuVoyage("e1", "Martin", "Léa", "p1", "3A", "bloque")
        assertTrue(PiecesVues.etatBloque(e))
        assertEquals("3A · Bloqué", PiecesVues.detail(e))
        assertFalse(PiecesVues.etatBloque(e.copy(etat = "pret")))
        assertTrue("aucune photo" in PiecesVues.question(e, "cni"))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "voyages_terrain",
            mapOf(
                "page_famille" to { c -> c.pageSortieFamille("s1") },
                "participants" to { c -> c.elevesDuVoyage("s1") },
                "piece_vue" to { c -> c.noterPieceVue("s1", "p1", "cni") },
            ),
        )
    }
}
