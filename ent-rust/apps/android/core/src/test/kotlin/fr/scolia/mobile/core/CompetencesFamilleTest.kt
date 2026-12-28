package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Compétences de l'enfant (socle 22, lecture seule). */
class CompetencesFamilleTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val json = """[
      {"id":"p1","eleve_id":"e1","element_id":"x1","element_code":"D1","element_libelle":"Lire et comprendre","composante":"Langages","date":"2026-11-20","statut":"positionne","niveau_code":"M3","niveau_libelle":"Maîtrise satisfaisante","echelle_code":"maitrise","source":"prof","version":1,"publie":true,"annule_le":null,"element_retire":false},
      {"id":"p2","eleve_id":"e1","element_id":"x2","element_code":"D2","element_libelle":"Calculer","composante":null,"date":"2026-12-02","statut":"absent","niveau_code":null,"niveau_libelle":null,"source":"prof","version":1,"publie":true,"element_retire":false},
      {"id":"p3","eleve_id":"e1","element_id":"x3","element_code":"D3","element_libelle":"Annulé","date":"2026-12-03","statut":"positionne","niveau_code":"M1","annule_le":"2026-12-04T08:00:00Z"}]"""

    @Test
    fun module_pour_la_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_COMPETENCES))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_COMPETENCES))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cahier.ecrire", "mes_classes"))).contient(MODULE_COMPETENCES))
    }

    @Test
    fun lecture_ordre_et_libelles() = runTest {
        val s = FauxServeur(mapOf("GET /competences/eleves/e1/positionnements" to ReponseHttp(200, json)))
        val l = CompetencesFamille.ordonner(client(s).positionnementsEleve("e1"))
        assertEquals(listOf("p2", "p1"), l.map { it.id })
        assertEquals("Absent", CompetencesFamille.resultat(l[0]))
        assertEquals("Maîtrise satisfaisante", CompetencesFamille.resultat(l[1]))
        assertEquals("Langages · 20/11/2026", CompetencesFamille.detail(l[1]))
        assertEquals("02/12/2026", CompetencesFamille.detail(l[0]))
    }

    @Test
    fun fixtures_du_bilan_de_cycle_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "bilans_cycle",
            mapOf(
                "liste" to { c -> assertEquals(3, c.bilansCycle("e1").single().composantes.single().niveau) },
                "connaissance" to { c -> c.bilanPrendreConnaissance("e1", "b1") },
            ),
        )
    }

    @Test
    fun bilan_de_cycle_lu_et_libelle() {
        val j = """[{"id":"b","cycle":4,"synthese":"Bien","composantes":[{"composante":"MET_APP","niveau":3}],"pris_connaissance":true,"eleve_id":"e"}]"""
        val l = kotlinx.serialization.json.Json { ignoreUnknownKeys = true }.decodeFromString(kotlinx.serialization.builtins.ListSerializer(BilanCycle.serializer()), j)
        assertEquals(true, l.single().prisConnaissance)
        assertEquals("Maîtrise satisfaisante", BilansCycle.libelleNiveau(l.single().composantes.single().niveau))
    }
}
