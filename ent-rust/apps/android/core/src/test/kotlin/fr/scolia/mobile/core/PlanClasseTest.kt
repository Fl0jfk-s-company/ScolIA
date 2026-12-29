package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Plan de classe (N5). */
class PlanClasseTest {
    private val plan = """{"cours_id":"c1","libelle":"Maths","cible":"6A","rangees":2,"colonnes":3,"version":4,
        "places":[{"rang":1,"colonne":1,"eleve_id":"a"},{"rang":1,"colonne":2,"eleve_id":"b"}],
        "eleves":[{"id":"a","nom":"Martin","prenom":"Léa"},{"id":"b","nom":"Noël","prenom":"Sam"},{"id":"c","nom":"Petit","prenom":"Lou"}],
        "modifiable":true}"""

    @Test
    fun lecture_echange_et_enregistrement() = runTest {
        val s = FauxServeur(mapOf(
            "GET /cahier/plan-classe/cours/c1" to ReponseHttp(200, plan),
            "PUT /cahier/plan-classe/cours/c1" to ReponseHttp(200, plan),
        ))
        val c = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
        val p = c.planClasse("c1")
        assertEquals("Léa Martin", PlanClasseRegles.nom(p, "a"))
        assertEquals(listOf("c"), PlanClasseRegles.sansPlace(p).map { it.id })

        val echange = PlanClasseRegles.deplacer(p, "a", 1, 2)
        assertEquals("a", PlanClasseRegles.occupant(echange, 1, 2))
        assertEquals("b", PlanClasseRegles.occupant(echange, 1, 1))
        val remplace = PlanClasseRegles.deplacer(echange, "c", 1, 1)
        assertEquals(listOf("b"), PlanClasseRegles.sansPlace(remplace).map { it.id })
        assertNull(PlanClasseRegles.occupant(remplace, 2, 1))

        c.enregistrerPlanClasse("c1", PlanClasseRegles.corps(echange), "k")
        assertTrue(s.recues.last().corps!!.contains("\"version\":4"))
    }
}
