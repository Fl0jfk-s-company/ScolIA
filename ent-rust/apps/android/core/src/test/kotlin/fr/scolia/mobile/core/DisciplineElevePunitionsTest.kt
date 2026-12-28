package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** L'élève lit ses punitions et retenues seulement si l'établissement l'a coché : le serveur juge, la section s'efface sinon. */
class DisciplineElevePunitionsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun reglage_coche_l_eleve_lit_ses_punitions() = runTest {
        val s = FauxServeur(mapOf(
            "GET /eleves/e1/discipline/punitions-famille" to ReponseHttp(200, """[{"id":"p1","numero":"P-1","type_libelle":"Devoir supplémentaire","nature":"devoir_supplementaire","motif":"Bavardages répétés en cours.","travail":"Fiche d'exercices.","echeance":null,"donnee_le":"2026-12-10T09:00:00Z","etat":"donnee","etat_libelle":"Donnée","retenue_debut":null,"retenue_fin":null,"retenue_lieu":null,"contestable":false,"contestation_en_cours":false,"contestation_issue":null,"contestation_reponse":null}]"""),
        ))
        val l = client(s).mesPunitions("e1")!!
        assertEquals(1, l.size)
        assertEquals("Bavardages répétés en cours.", l[0].motif)
        assertTrue(!l[0].contestable)
    }

    @Test
    fun reglage_eteint_le_serveur_refuse_et_la_section_disparait() = runTest {
        val s = FauxServeur(mapOf("GET /eleves/e1/discipline/punitions-famille" to ReponseHttp(403, "interdit")))
        assertNull(client(s).mesPunitions("e1"))
    }

    @Test
    fun le_texte_de_perimetre_ne_promet_rien_sans_le_reglage() {
        assertTrue(MaDiscipline.PERIMETRE.contains("Si votre établissement l'a autorisé"))
    }
}
