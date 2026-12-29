package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/** Exercices à correction automatique, côté élève (socle 20, C10). */
class CahierExercicesTest {
    private val tentative = """{"id":"te1","travail_id":"t1","exercice_id":"e1","titre":"QCM","consigne":"","numero":1,
        "commencee_le":"2027-01-01T08:00:00Z","terminee_le":null,"terminee_par":null,"fin_prevue_le":null,"secondes_restantes":65,
        "reprise":false,"score_propose":null,"bareme":3.5,"correction":"remise","corrections":[],
        "questions":[{"id":"q1","rang":1,"type":"choix_unique","enonce":"?","points":2.0,"choix":[{"id":"a","libelle":"A"},{"id":"b","libelle":"B"}],"propositions":[],"nb_trous":0}],
        "reponses":[{"question_id":"q1","elements":[{"rang":1,"choix_id":"a","valeur":null}]}]}"""

    @Test
    fun passation_reponse_et_remise() = runTest {
        val s = FauxServeur(mapOf(
            "GET /cahier/c10/travaux/t1/passation" to ReponseHttp(200, """[{"exercice_id":"e1","ordre":1,"titre":"QCM","consigne":"","nb_questions":1,
                "bareme":3.5,"tentatives_max":2,"tentatives_faites":1,"duree_accordee_min":null,"correction":"remise",
                "tentative_ouverte_id":null,"dernier_score":1.0,"peut_commencer":true}]"""),
            "POST /cahier/c10/travaux/t1/exercices/e1/tentatives" to ReponseHttp(200, tentative),
            "PUT /cahier/c10/tentatives/te1/reponses/q1" to ReponseHttp(200, """{"question_id":"q1","enregistree_le":"2027-01-01T08:00:01Z","correction":null}"""),
            "POST /cahier/c10/tentatives/te1/terminer" to ReponseHttp(200, tentative),
        ))
        val c = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
        val e = c.exercicesDuTravail("t1").single()
        assertEquals("Recommencer", ExercicesRegles.action(e))
        val t = c.commencerExercice("t1", "e1", "app-1")
        assertEquals("""{"appareil":"app-1"}""", s.recues.last().corps)
        assertEquals(setOf("a"), ExercicesRegles.choixRetenus(t.reponses.single().elements))
        c.repondreExercice("te1", "q1", "app-1", ExercicesRegles.elementsTexte("  douze "))
        assertEquals("""{"appareil":"app-1","elements":[{"rang":1,"valeur":"douze"}]}""", s.recues.last().corps)
        assertEquals("te1", c.terminerExercice("te1", "app-1").id)
    }

    @Test
    fun regles_de_saisie_et_de_correction() {
        assertEquals("3,5", ExercicesRegles.nombre(3.5))
        assertEquals("1:05", ExercicesRegles.minuteur(65))
        assertNull(ExercicesRegles.elementsOrdre(mapOf("a" to 1, "b" to 1)))
        assertEquals(listOf("b", "a"), ExercicesRegles.elementsOrdre(mapOf("a" to 2, "b" to 1))!!.map { it.choixId })
        assertEquals(listOf(2), ExercicesRegles.elementsTrous(listOf("", "x")).map { it.rang })
        val q = QuestionSujet("q", 1, "choix_unique", choix = listOf(ChoixSujet("a", "Oui")))
        val c = CorrectionExercice("q", correcte = false, points = 0.0, choixCorrects = listOf("a"), complete = true)
        assertEquals("Incorrect : 0 point.", ExercicesRegles.verdict(c))
        assertEquals(listOf("Bonne réponse : Oui"), ExercicesRegles.corrige(q, c))
        assertEquals(emptyList(), ExercicesRegles.corrige(q, c.copy(complete = false)))
    }
}
