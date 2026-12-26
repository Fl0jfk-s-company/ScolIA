package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/** Historique d'une ligne d'appel et incohérences : décodage, libellés, tri, contrat. */
class HistoriqueAppelTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val histo = """[
      {"version":1,"etat_avant":null,"etat_apres":"absent","minutes":null,"canal":"web","motif_code":"saisie","motif_texte":null,"cree_le":"2026-12-10T09:42:00Z","auteur_id":"u1"},
      {"version":2,"etat_avant":"absent","etat_apres":"retard","minutes":12,"canal":"hors_ligne","motif_code":"erreur_saisie","motif_texte":"Arrivé par l'accueil","cree_le":"2026-12-10T10:05:00Z"}]"""

    @Test
    fun historique_trie_et_libelle() = runTest {
        val s = FauxServeur(mapOf("GET /appels/a1/lignes/e1/historique" to ReponseHttp(200, histo)))
        val l = HistoriqueAppel.trier(client(s).historiqueLigneAppel("a1", "e1"))
        assertEquals(listOf(2, 1), l.map { it.version })
        assertEquals("Absent → En retard (12 min)", HistoriqueAppel.titre(l[0]))
        assertEquals("Absent", HistoriqueAppel.titre(l[1]))
        assertEquals("10/12/2026 à 11:05 · appli, hors ligne · Erreur de saisie : Arrivé par l'accueil", HistoriqueAppel.detail(l[0]))
        assertEquals("10/12/2026 à 10:42 · web · Saisie", HistoriqueAppel.detail(l[1]))
        assertNull(HistoriqueAppel.libelleMotif(null, " "))
        assertEquals("n'importe quoi", HistoriqueAppel.quand("n'importe quoi"))
        // Horodatage à la microseconde, passage au lendemain à Paris.
        assertEquals("01/07/2027 à 00:30", HistoriqueAppel.quand("2027-06-30T22:30:00.123456Z"))
        assertEquals("Non pointé → Présent, dispensé", HistoriqueAppel.titre(LigneHistoriqueAppel(1, "non_pointe", "present_dispense")))
    }

    @Test
    fun incoherences() = runTest {
        val s = FauxServeur(mapOf("GET /appels/a1/incoherences" to ReponseHttp(200, """[{"eleve_id":"e1","code":"absent_puis_present"}]""")))
        val l = client(s).incoherencesAppel("a1")
        assertEquals("Absent puis présent sur la même journée", HistoriqueAppel.libelleIncoherence(l.single().code))
        assertEquals("code_futur", HistoriqueAppel.libelleIncoherence("code_futur"))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "historique_appel",
            mapOf(
                "historique" to { c -> c.historiqueLigneAppel("a1", "e1") },
                "incoherences" to { c -> c.incoherencesAppel("a1") },
            ),
        )
    }
}
