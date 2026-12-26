package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Conseil de classe (socle 23) : visibilité, chemins appelés, décodage des réponses de `conseils_s23.rs` et règles d'écran. */
class ConseilsSeanceTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val fiche = """{"conseil":{"id":"c1","classe":"6A","periode":"1er trimestre","debut":"2026-12-08T15:30:00Z",
        "debut_local":"08/12/2026 16:30","salle":null,"president":"B. L.","etat":"prepare"},"classe_id":"x","periode_id":"y",
        "eleves":[{"eleve_id":"e1","nom":"Arnaud Alexis","moyenne_generale":8.01,"absences":1,"absences_non_justifiees":1,"retards":1}],
        "participants":[],"mentions":[],"peut_preparer":true,"preside":true,"secretaire_de_seance":false}"""

    @Test
    fun la_fiche_se_decode_et_decide_des_gestes() = runTest {
        val s = FauxServeur(mapOf("GET /conseils/c1" to ReponseHttp(200, fiche)))
        val f = client(s).ficheConseil("c1")
        assertEquals("Moyenne 8,01 · 1 demi-journée(s) d'absence · 1 retard(s)", ConseilsSeance.resumeEleve(f.eleves.single()))
        assertTrue(ConseilsSeance.peutOuvrirSeance(f))
        assertTrue(ConseilsSeance.peutDeposerAvis(f))
        assertFalse(ConseilsSeance.peutArreter(f))
    }

    @Test
    fun l_arret_garde_ce_que_le_web_a_saisi_et_exige_le_motif_seulement_s_il_est_deja_arrete() {
        val ancien = ExamenConseil("e1", "arrete", "A", "favorable", "passage", null, listOf("m1"))
        val c = ConseilsSeance.corpsArret("e1", " Bien. ", setOf("m2"), ancien, "Erreur de saisie")
        assertEquals("Bien.", c.appreciation)
        assertEquals("favorable", c.avisExamen)
        assertEquals("passage", c.propositionNature)
        assertEquals("Erreur de saisie", c.motifModification)
        assertNull(ConseilsSeance.corpsArret("e1", "", emptySet(), null, "x").motifModification)
    }

    @Test
    fun visible_du_personnel_qui_prepare_des_conseils_seulement() {
        val d = ConseilsSeance.DECLARATION
        fun ctx(p: Profil, droits: List<Droit>) = ContexteModule(p, droits, false, emptySet())
        assertFalse(d.visiblePour(ctx(Profil.PERSONNEL, emptyList())))
        assertFalse(d.visiblePour(ctx(Profil.FAMILLE, emptyList())))
        assertTrue(RegistreModules.declarations.any { it.module == ConseilsSeance.MODULE })
    }
}
