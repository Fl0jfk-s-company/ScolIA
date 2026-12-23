package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Suivi des évaluations mobile (socle 21, V10 et V11) : décodage du JSON du serveur, requêtes émises, règles d'écran, droits. */
class SuiviEvaluationsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun les_alertes_d_un_cours_se_lisent_par_cours_et_periode() = runTest {
        val s = FauxServeur(mapOf(
            "GET /eva/v11/cours/c1/alertes?periode=p1" to ReponseHttp(200,
                """{"cours_id":"c1","cours_libelle":"Maths 3e A","periode_id":"p1","seuils":{"position":"normal","note_basse_m":8000},
                   "effectif":24,"sous_seuil":2,"mention":"Aide à repérer.",
                   "eleves":[
                     {"eleve_id":"e2","nom":"Zola","prenom":"Émile","moyenne_cours_m":7250,"alertes":[{"regle":"cours_sous_seuil","libelle":"Moyenne du cours sous le seuil","faits":["7,25 sous 8,00"]}]},
                     {"eleve_id":"e3","nom":"Adam","prenom":"Paul","moyenne_cours_m":null,"alertes":[]},
                     {"eleve_id":"e1","nom":"Bernard","prenom":"Anne","moyenne_cours_m":6000,"alertes":[{"regle":"cours_sous_seuil","libelle":"Moyenne du cours sous le seuil","faits":[]}]}]}"""),
        ))
        val a = client(s).alertesCours("c1", "p1")
        assertEquals("Maths 3e A", a.coursLibelle)
        assertEquals("2 élèves sous le seuil sur 24.", SuiviEvaluations.resume(a))
        // Seuls les élèves avec alerte, par nom (jamais classés par moyenne).
        assertEquals(listOf("Anne Bernard", "Émile Zola"), SuiviEvaluations.elevesEnAlerte(a).map(SuiviEvaluations::nomComplet))
        assertEquals("GET", s.recues.single().methode)
    }

    @Test
    fun les_evaluations_non_publiees_se_lisent_en_une_requete() = runTest {
        val s = FauxServeur(mapOf(
            "GET /eva/v10/non-publiees" to ReponseHttp(200,
                """{"jour":"2026-12-19","delai_jours":14,"evaluations":[
                   {"evaluation_id":"v1","date_eval":"2026-11-20","jours":29,"cours_id":"c1","cours_libelle":"Maths 3e A","titre":"Contrôle","resultats_saisis":22,"en_cours_de_correction":false,"publication_programmee":false,"professeurs":["u1"]},
                   {"evaluation_id":"v2","date_eval":"2026-12-10","jours":9,"cours_id":"c2","cours_libelle":"Histoire 4e B","titre":"Évaluation","resultats_saisis":0,"en_cours_de_correction":true,"publication_programmee":false,"professeurs":[]}]}"""),
        ))
        val n = client(s).evaluationsNonPubliees()
        assertEquals("2 évaluations en attente de publication depuis plus de 14 jours.", SuiviEvaluations.resumeNonPubliees(n))
        assertEquals("depuis 29 jours", SuiviEvaluations.retard(n.evaluations[0]))
        assertEquals("22 résultats saisis", SuiviEvaluations.etat(n.evaluations[0]))
        assertEquals("En cours de correction", SuiviEvaluations.etat(n.evaluations[1]))
        assertEquals("20/11/2026", SuiviEvaluations.jour(n.evaluations[0].dateEval))
    }

    @Test
    fun la_moyenne_s_affiche_en_centiemes_sans_calcul_metier() {
        assertEquals("12,50", SuiviEvaluations.moyenne(12_500))
        assertEquals("7,25", SuiviEvaluations.moyenne(7_250))
        assertEquals("7,03", SuiviEvaluations.moyenne(7_025))
        assertEquals("0,00", SuiviEvaluations.moyenne(0))
        assertEquals("—", SuiviEvaluations.moyenne(null))
    }

    @Test
    fun la_periode_par_defaut_est_celle_du_jour() {
        val p1 = PeriodeEva("p1", "T1", "Trimestre 1", "2026-09-01", "2026-12-04")
        val p2 = PeriodeEva("p2", "T2", "Trimestre 2", "2026-12-05", "2027-03-05")
        val p3 = PeriodeEva("p3", "T3", "Trimestre 3", "2027-03-06", "2027-06-30")
        assertEquals("p2", SuiviEvaluations.periodeParDefaut(listOf(p1, p2, p3), "2026-12-19")?.id)
        // Entre deux périodes : la dernière commencée ; avant la première : la première.
        assertEquals("p1", SuiviEvaluations.periodeParDefaut(listOf(p1, PeriodeEva("p9", "T9", "Plus tard", "2026-12-20", "2027-01-31")), "2026-12-10")?.id)
        assertEquals("p1", SuiviEvaluations.periodeParDefaut(listOf(p2, p1), "2026-08-01")?.id)
        assertEquals(null, SuiviEvaluations.periodeParDefaut(emptyList(), "2026-12-19"))
    }

    @Test
    fun les_libelles_d_effectif_sont_accordes() {
        fun a(eff: Int, sous: Int) = AlertesCours("c", "x", "p", eff, sous)
        assertEquals("Aucun élève dans ce cours sur la période.", SuiviEvaluations.resume(a(0, 0)))
        assertEquals("Aucun élève sous le seuil sur 5.", SuiviEvaluations.resume(a(5, 0)))
        assertEquals("1 élève sous le seuil sur 5.", SuiviEvaluations.resume(a(5, 1)))
        val vide = EvaluationsNonPubliees("2026-12-19", 14)
        assertEquals("Aucune évaluation en attente de publication depuis plus de 14 jours.", SuiviEvaluations.resumeNonPubliees(vide))
    }

    @Test
    fun le_suivi_se_montre_selon_les_droits() {
        fun me(role: String) = Me("u1", "x@y.fr", "e1", role, null)
        val prof = Capacites.espacePour(me("prof"), listOf(Droit("notes.saisir", "mes_classes")))
        assertTrue(prof.contient(SuiviEvaluations.MODULE_ALERTES))
        assertFalse(prof.contient(SuiviEvaluations.MODULE_NON_PUBLIEES))
        val dir = Capacites.espacePour(me("direction"), listOf(Droit("periodes.verrouiller", "etablissement")))
        assertTrue(dir.contient(SuiviEvaluations.MODULE_NON_PUBLIEES))
        assertFalse(dir.contient(SuiviEvaluations.MODULE_ALERTES))
        // Une portée « mes classes » ne donne pas la vue de direction.
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("periodes.verrouiller", "mes_classes"))).contient(SuiviEvaluations.MODULE_NON_PUBLIEES))
        // Ni la famille ni l'élève ne voient ces écrans, même avec des droits.
        for (role in listOf("parent", "eleve")) {
            val e = Capacites.espacePour(Me("u1", "x@y.fr", "e1", role, if (role == "eleve") "el1" else null), listOf(Droit("periodes.verrouiller", "etablissement")))
            assertFalse(e.contient(SuiviEvaluations.MODULE_ALERTES))
            assertFalse(e.contient(SuiviEvaluations.MODULE_NON_PUBLIEES))
        }
        assertEquals("/eva/", SuiviEvaluations.PREFIXE_CHEMINS)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "suivi_evaluations",
            mapOf(
                "alertes_cours" to { c -> c.alertesCours("c1", "p1") },
                "non_publiees" to { c -> c.evaluationsNonPubliees() },
            ),
        )
    }
}
