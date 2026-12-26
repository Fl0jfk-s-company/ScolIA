package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.test.runTest

/** Compétences d'une évaluation (socle 22, C2) : lecture et saisie des cases par le vrai client. */
class CompetencesEvaluationContratTest {
    @Test
    fun `seules les cases changees partent et une case videe s annule`() {
        val c = CaseCompetence("e1", "maitrise", "positionne", "fragile")
        val g = GrilleCompetences("ev", "C", "2027-03-08", true, emptyList(), listOf(LigneCompetences("el", "N", "P", null, true, listOf(c))))
        assertEquals(emptyList<SaisieCaseCompetence>(), CompetencesEvaluation.modifications(g, mapOf("el|e1" to "n:fragile")))
        assertEquals(listOf(SaisieCaseCompetence("el", "e1")), CompetencesEvaluation.modifications(g, mapOf("el|e1" to "")))
        assertEquals("autre", CompetencesEvaluation.modifications(g, mapOf("el|e1" to "nv:autre")).single().motif)
    }

    @Test
    fun `un non evaluable enregistre n affiche pas un motif invente`() {
        val v = CompetencesEvaluation.valeur(CaseCompetence("e1", "maitrise", "non_evaluable"))
        assertEquals("Non évaluable", CompetencesEvaluation.options(null, v).single { it.first == v }.second)
        assertEquals(emptyList<Pair<String, String>>(), CompetencesEvaluation.options(null, "ne").filter { it.first == v })
    }

    @Test
    fun `les fixtures du contrat sont decodees par le vrai client`() = runTest {
        ContratModule.verifier(
            "competences_evaluation",
            mapOf(
                "grille" to { c -> c.competencesEvaluation("ev") },
                "saisie" to { c -> c.saisirCompetencesEvaluation("ev", SaisirColonnesBody(emptyList())) },
            ),
        )
    }
}
