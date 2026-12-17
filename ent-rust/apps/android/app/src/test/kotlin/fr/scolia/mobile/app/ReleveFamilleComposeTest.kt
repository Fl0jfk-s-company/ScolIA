package fr.scolia.mobile.app

import android.app.Application
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ApplicationProvider
import fr.scolia.mobile.app.ecrans.EcranDiscipline
import fr.scolia.mobile.app.ecrans.EcranReleve
import fr.scolia.mobile.app.ui.ThemeScolIA
import fr.scolia.mobile.core.ApiClient
import fr.scolia.mobile.core.CacheMemoire
import fr.scolia.mobile.core.Capacites
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.LecteurHorsLigne
import fr.scolia.mobile.core.Me
import fr.scolia.mobile.core.Rattachement
import fr.scolia.mobile.core.ReponseHttp
import fr.scolia.mobile.core.RequeteHttp
import fr.scolia.mobile.core.Transport
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import kotlin.test.assertTrue

private const val RELEVE = """{"eleve_id":"e1","periode_id":"t1","periode_libelle":"Trimestre 1","echelle_m":20000,"provisoire":true,
 "mention_provisoire":"Moyenne provisoire","calendrier":{"date_debut":"2026-09-01","date_fin":"2026-12-18","date_conseil":"2026-12-15"},
 "matieres":[{"matiere_id":"m1","matiere_libelle":"Mathématiques","moyenne_m":14500,"coef_m":3000,"explication":["2 notes comptent."],
   "resultats":[{"evaluation_id":"v1","titre":"Contrôle 1","date_eval":"2026-10-10","statut":"note","valeur_m":13000,"bareme_m":20000,"coef_m":1000,
   "stats":{"effectif":24,"moyenne_m":11250,"min_m":4000,"max_m":19000}}]}],
 "moyenne_generale_m":14500,"explication_generale":["Moyenne pondérée."],"retirees":[]}"""

private const val A_VENIR = """{"eleve_id":"e1","jour":"2026-12-06","evaluations":[],
 "rattrapages":[{"rattrapage_id":"r1","evaluation_titre":"Contrôle 2","matiere_libelle":"Maths","nature":"rattrapage","prevu_le":"2026-12-12",
 "heure":"13:30:00","lieu":"Salle 12","modalite":"Sur table","echeance":"2026-12-19"}],"dispenses":[]}"""

/** Serveur factice de la vue famille : journal des écritures et des lectures. */
private class FauxFamille : Transport {
    val ecritures = mutableListOf<String>()
    val lectures = mutableListOf<String>()
    override suspend fun executer(requete: RequeteHttp): ReponseHttp {
        val chemin = "/" + requete.url.substringAfter("://").substringAfter('/')
        lectures += "${requete.methode} $chemin"
        return when {
            requete.methode == "GET" && chemin == "/evaluations/periodes" ->
                ReponseHttp(200, """[{"id":"t1","code":"T1","libelle":"Trimestre 1","date_debut":"2026-09-01","date_fin":"2026-12-18","statut":"ouverte"}]""")
            requete.methode == "GET" && chemin.startsWith("/eva/v7/eleves/e1/releve") -> ReponseHttp(200, RELEVE)
            requete.methode == "GET" && chemin == "/eva/v7/eleves/e1/a-venir" -> ReponseHttp(200, A_VENIR)
            requete.methode == "GET" && chemin == "/eva/v7/glossaire" ->
                ReponseHttp(200, """[{"categorie":"statut","terme":"Absent","abreviation":"Abs","definition":"L'élève était absent."}]""")
            else -> ReponseHttp(404, """{"error":"inconnu"}""")
        }
    }
}

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class ReleveFamilleComposeTest {
    @get:Rule val rule = createComposeRule()
    private lateinit var modele: AppModele
    private val rattachement = Rattachement("https://lpnb.scolia.fr", "lpnb", "Lycée Pierre Nord")

    @Before
    fun prepare() {
        modele = AppModele(ApplicationProvider.getApplicationContext())
    }

    private fun brancher(api: FauxFamille): EtatConnexion.Connecte {
        val client = ApiClient(rattachement.baseUrl, api, { "jeton-test" })
        val m = Me("u1", "x@lpnb.fr", "e", "eleve", "e1", 1, "complete", "passkey", "mobile", false)
        val c = EtatConnexion.Connecte(m, Capacites.espacePour(m, emptyList()))
        modele.brancherPourTest(rattachement, client, LecteurHorsLigne(client, CacheMemoire(), { "t" }), c)
        return c
    }

    private fun attendreTexte(t: String) = rule.waitUntil(5_000) { rule.onAllNodesWithText(t, substring = true).fetchSemanticsNodes().isNotEmpty() }

    @Test
    fun le_releve_dit_provisoire_montre_la_moyenne_du_serveur_et_les_rattrapages() {
        val api = FauxFamille()
        val c = brancher(api)
        rule.setContent { ThemeScolIA { EcranReleve(modele, c) } }
        attendreTexte("Moyenne provisoire")
        rule.onNodeWithTag("releve-provisoire").assertIsDisplayed()
        attendreTexte("Mathématiques")
        attendreTexte("14,5")
        attendreTexte("13,0 / 20,0")
        attendreTexte("Classe (24 élèves notés)")
        attendreTexte("Rattrapage : Contrôle 2")
        attendreTexte("Salle 12")
        assertTrue(api.lectures.none { it.contains("classement") || it.contains("rang") }, "aucun classement")
    }

    @Test
    fun le_glossaire_s_ouvre_a_la_demande() {
        val api = FauxFamille()
        val c = brancher(api)
        rule.setContent { ThemeScolIA { EcranReleve(modele, c) } }
        attendreTexte("Mathématiques")
        assertTrue(api.lectures.none { it.endsWith("/eva/v7/glossaire") }, "glossaire non chargé avant l'ouverture")
        rule.onNodeWithTag("glossaire-bouton").performScrollTo().performClick()
        attendreTexte("L'élève était absent.")
        rule.onNodeWithText("Masquer le glossaire").assertIsDisplayed()
    }
}
