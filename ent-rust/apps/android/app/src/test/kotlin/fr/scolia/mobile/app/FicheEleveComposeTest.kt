package fr.scolia.mobile.app

import android.app.Application
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ApplicationProvider
import fr.scolia.mobile.app.ecrans.EcranEleves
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

/** Serveur factice de la fiche élève allégée : un statut et un corps par chemin, journal des appels. */
private class FauxEleves(private val statutFiche: Int = 200) : Transport {
    val appels = mutableListOf<String>()
    override suspend fun executer(requete: RequeteHttp): ReponseHttp {
        val chemin = "/" + requete.url.substringAfter("://").substringAfter('/')
        appels += "${requete.methode} $chemin"
        return when {
            chemin.startsWith("/eleves/liste") -> ReponseHttp(200, """{"eleves":[{"id":"e1","prenom":"Léa","nom":"Durand","classe":"5A","statut":"actif"}],"total":1,"decalage":0,"limite":30,"tronque":false,"portee":"perimetre","classes":["5A"]}""")
            chemin == "/eleves/e1" -> if (statutFiche == 200) ReponseHttp(200, """{"id":"e1","nom":"Durand","prenom":"Léa","ine":"123456789AB","date_naissance":"2012-03-04","status":"actif","classe":"5A","regime":"demi-pensionnaire","site":"Collège","masques":[]}""") else ReponseHttp(statutFiche, """{"error":"x"}""")
            chemin == "/eleves/e1/synthese" -> ReponseHttp(200, """{"eleve_id":"e1","pastilles":[{"code":"pai","domaine":"sante","libelle":"PAI en cours","gravite":"alerte","valeur_date":"2027-06-30"}],"tuiles":[]}""")
            else -> ReponseHttp(404, """{"error":"inconnu"}""")
        }
    }
}

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class FicheEleveComposeTest {
    @get:Rule val rule = createComposeRule()
    private lateinit var modele: AppModele
    private val rattachement = Rattachement("https://lpnb.scolia.fr", "lpnb", "Lycée Pierre Nord")

    @Before
    fun prepare() {
        modele = AppModele(ApplicationProvider.getApplicationContext())
    }

    private fun brancher(api: FauxEleves) {
        val client = ApiClient(rattachement.baseUrl, api, { "jeton-test" })
        val m = Me("u1", "x@lpnb.fr", "e", "prof", null, 1, "complete", "passkey", "mobile", false)
        val c = EtatConnexion.Connecte(m, Capacites.espacePour(m, emptyList()))
        modele.brancherPourTest(rattachement, client, LecteurHorsLigne(client, CacheMemoire(), { "t" }), c)
    }

    private fun attendreTexte(t: String) = rule.waitUntil(5_000) { rule.onAllNodesWithText(t, substring = true).fetchSemanticsNodes().isNotEmpty() }

    @Test
    fun recherche_puis_fiche_allegee_avec_pastille_sans_identifiant() {
        val api = FauxEleves()
        brancher(api)
        rule.setContent { ThemeScolIA { EcranEleves(modele) } }
        attendreTexte("Léa Durand")
        rule.onNodeWithTag("eleves-recherche").performTextInput("Léa")
        rule.onNodeWithTag("eleves-chercher").performClick()
        rule.waitUntil(5_000) { api.appels.any { it.contains("q=L%C3%A9a") } }
        rule.onNodeWithTag("eleve-e1").performClick()
        attendreTexte("demi-pensionnaire")
        attendreTexte("PAI en cours")
        attendreTexte("jusqu'au 30/06/2027")
        assertTrue(rule.onAllNodesWithText("123456789AB", substring = true).fetchSemanticsNodes().isEmpty(), "l'INE n'est jamais affiché")
        assertTrue(rule.onAllNodesWithText("04/03/2012", substring = true).fetchSemanticsNodes().isEmpty(), "la date de naissance non plus")
    }

    @Test
    fun une_fiche_refusee_se_lit_information_non_disponible() {
        brancher(FauxEleves(statutFiche = 404))
        rule.setContent { ThemeScolIA { EcranEleves(modele) } }
        attendreTexte("Léa Durand")
        rule.onNodeWithTag("eleve-e1").performClick()
        attendreTexte("Information non disponible.")
    }
}
