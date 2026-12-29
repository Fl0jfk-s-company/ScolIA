package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/** Offres, candidatures et avenants côté famille (socle 39, lot ST1). */
class OffresStageTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun les_avenants_se_demandent_pour_un_stage() = runTest {
        // Sans le stage, la liste est réservée à l'équipe ; l'organisme peut manquer.
        val s = FauxServeur(
            mapOf(
                "GET /stages/avenants?stage=s1" to ReponseHttp(
                    200,
                    """[{"id":"a1","stage_id":"s1","eleve":"Léa","organisme":null,"origine":"famille","nouveau_du":null,"nouveau_au":"2027-02-12","nouveau_tuteur":null,"motif":"Fermeture","etat":"a_signer","reponse":null,"cree_le":"2027-02-01","signe_le":null}]""",
                ),
            ),
        )
        val l = client(s).avenantsStage("s1")
        assertEquals("À signer sur papier", OffresStage.etatAvenant(l.single().etat))
        assertNull(l.single().organisme)
    }

    @Test
    fun seules_les_offres_publiees_avec_une_place_s_affichent() {
        fun o(id: String, etat: String, places: Int) = OffreStage(id, "Vente", etat = etat, placesRestantes = places)
        val l = listOf(o("1", "publiee", 1), o("2", "proposee", 1), o("3", "publiee", 0), o("4", "refusee", 1))
        assertEquals(listOf("1"), OffresStage.ouvertes(l).map { it.id })
    }
}
