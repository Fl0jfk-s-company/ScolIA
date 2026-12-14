package fr.scolia.mobile.app

import android.app.Application
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import fr.scolia.mobile.app.ecrans.EcranElevesAmenages
import fr.scolia.mobile.app.ecrans.EcranMesConvocations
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
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** Serveur factice du lot IN10b : un statut et un corps par « MÉTHODE /chemin », journal des appels. */
private class FauxIn10b(private val eleves: String = "[]", private val convocations: String = "[]", private val statutEleves: Int = 200) : Transport {
    val appels = mutableListOf<String>()
    override suspend fun executer(requete: RequeteHttp): ReponseHttp {
        val chemin = "/" + requete.url.substringAfter("://").substringAfter('/')
        appels += "${requete.methode} $chemin"
        return when {
            requete.methode == "GET" && chemin == "/inclusion/mes-eleves-amenages" -> ReponseHttp(statutEleves, if (statutEleves == 200) eleves else """{"error":"interdit"}""")
            requete.methode == "POST" && chemin == "/inclusion/mesures/lecture" -> ReponseHttp(200, """[{"code":"tiers_temps","libelle":"Tiers-temps"}]""")
            requete.methode == "GET" && chemin.startsWith("/inclusion/mes-convocations") -> ReponseHttp(200, convocations)
            else -> ReponseHttp(404, """{"error":"inconnu"}""")
        }
    }
}

private const val UN_ELEVE = """[{"eleve_id":"e1","nom":"Durand","prenom":"Léa","classe":"5A","mesures":[{"code":"tiers_temps","libelle":"Tiers-temps"}],"lu":false}]"""
private const val UNE_CONVOCATION = """[{"reunion_id":"r1","eleve_id":"e1","nom":"Durand","prenom":"Léa","nature":"ess","jour":"2027-01-12",
 "heure":"14:30:00","lieu":"Salle 12","statut":"planifiee","qualite":"famille",
 "releve":[{"decision":"mesure_ajoutee","mesure_code":"tiers_temps","mesure_libelle":"Tiers-temps"}]}]"""

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class InclusionIn10bComposeTest {
    @get:Rule val rule = createComposeRule()
    private lateinit var modele: AppModele
    private val rattachement = Rattachement("https://lpnb.scolia.fr", "lpnb", "Lycée Pierre Nord")

    @Before
    fun prepare() {
        modele = AppModele(ApplicationProvider.getApplicationContext())
    }

    private fun brancher(api: FauxIn10b, role: String) {
        val client = ApiClient(rattachement.baseUrl, api, { "jeton-test" })
        val m = Me("u1", "x@lpnb.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
        val c = EtatConnexion.Connecte(m, Capacites.espacePour(m, emptyList()))
        modele.brancherPourTest(rattachement, client, LecteurHorsLigne(client, CacheMemoire(), { "t" }), c)
    }

    private fun attendreTexte(t: String) = rule.waitUntil(5_000) { rule.onAllNodesWithText(t, substring = true).fetchSemanticsNodes().isNotEmpty() }

    @Test
    fun le_professeur_voit_la_liste_et_l_ouverture_demande_confirmation_avant_l_accuse() {
        val api = FauxIn10b(eleves = UN_ELEVE)
        brancher(api, "prof")
        rule.setContent { ThemeScolIA { EcranElevesAmenages(modele) } }
        attendreTexte("Léa Durand")
        attendreTexte("Tiers-temps")
        attendreTexte("1 élève dont vous n'avez pas pris connaissance.")
        rule.onNodeWithTag("amenagements-e1").performClick()
        rule.onNodeWithText("Ouvrir les aménagements ?").assertIsDisplayed()
        assertTrue(api.appels.none { it.startsWith("POST") }, "aucun accusé avant la confirmation")
        rule.onNodeWithText("Ouvrir").performClick()
        rule.waitUntil(5_000) { api.appels.any { it == "POST /inclusion/mesures/lecture" } }
        // L'accusé fait, la liste est relue une seule fois de plus (pas de rafraîchissement automatique).
        rule.waitUntil(5_000) { api.appels.count { it == "GET /inclusion/mes-eleves-amenages" } == 2 }
    }

    @Test
    fun un_refus_du_serveur_donne_une_liste_vide_sans_dire_pourquoi() {
        brancher(FauxIn10b(statutEleves = 403), "prof")
        rule.setContent { ThemeScolIA { EcranElevesAmenages(modele) } }
        attendreTexte("Aucun élève à aménagement.")
    }

    @Test
    fun la_famille_lit_la_convocation_et_le_releve_sans_compte_rendu() {
        val api = FauxIn10b(convocations = UNE_CONVOCATION)
        brancher(api, "parent")
        rule.setContent { ThemeScolIA { EcranMesConvocations(modele) } }
        attendreTexte("Équipe de suivi de la scolarisation — Léa Durand")
        attendreTexte("12/01/2027 à 14 h 30")
        attendreTexte("Salle 12")
        attendreTexte("Mesure ajoutée : Tiers-temps")
        assertEquals(1, api.appels.count { it.startsWith("GET /inclusion/mes-convocations") })
    }

    @Test
    fun sans_convocation_l_ecran_est_vide_sans_erreur() {
        brancher(FauxIn10b(), "parent")
        rule.setContent { ThemeScolIA { EcranMesConvocations(modele) } }
        attendreTexte("Aucune convocation.")
    }
}
