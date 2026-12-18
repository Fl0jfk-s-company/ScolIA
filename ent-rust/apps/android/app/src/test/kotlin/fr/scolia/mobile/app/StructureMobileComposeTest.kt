package fr.scolia.mobile.app

import android.app.Application
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.test.core.app.ApplicationProvider
import fr.scolia.mobile.app.ecrans.EcranMesClasses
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

private class FauxStructure(private val statutCalendrier: Int = 200) : Transport {
    override suspend fun executer(requete: RequeteHttp): ReponseHttp {
        val chemin = "/" + requete.url.substringAfter("://").substringAfter('/')
        return when {
            chemin.startsWith("/referentiel/mes-enseignements") -> ReponseHttp(200, """[{"service_id":"s1","nature":"groupe","cible_code":"4B-ALL","classe_code":"4B","matiere_libelle":"Allemand","effectif":12,"professeur_principal":false,"libelle":"Allemand · 4B-ALL (groupe)"}]""")
            chemin.startsWith("/referentiel/calendrier") -> if (statutCalendrier == 200) ReponseHttp(200, """[{"jour":"2099-12-20","kind":"vacances","libelle":"Vacances de Noël"},{"jour":"2099-12-21","kind":"vacances","libelle":"Vacances de Noël"}]""") else ReponseHttp(statutCalendrier, """{"error":"interdit"}""")
            else -> ReponseHttp(404, """{"error":"inconnu"}""")
        }
    }
}

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class StructureMobileComposeTest {
    @get:Rule val rule = createComposeRule()
    private lateinit var modele: AppModele
    private val rattachement = Rattachement("https://lpnb.scolia.fr", "lpnb", "Lycée Pierre Nord")

    @Before
    fun prepare() {
        modele = AppModele(ApplicationProvider.getApplicationContext())
    }

    private fun brancher(api: FauxStructure) {
        val client = ApiClient(rattachement.baseUrl, api, { "jeton-test" })
        val m = Me("u1", "x@lpnb.fr", "e", "prof", null, 1, "complete", "passkey", "mobile", false)
        val c = EtatConnexion.Connecte(m, Capacites.espacePour(m, emptyList()))
        modele.brancherPourTest(rattachement, client, LecteurHorsLigne(client, CacheMemoire(), { "t" }), c)
    }

    private fun attendreTexte(t: String) = rule.waitUntil(5_000) { rule.onAllNodesWithText(t, substring = true).fetchSemanticsNodes().isNotEmpty() }

    @Test
    fun les_enseignements_et_les_fermetures_regroupees_s_affichent() {
        brancher(FauxStructure())
        rule.setContent { ThemeScolIA { EcranMesClasses(modele) } }
        attendreTexte("Allemand · 4B-ALL (groupe)")
        attendreTexte("Groupe — 12 élèves")
        attendreTexte("du 20/12/2099 au 21/12/2099")
    }

    @Test
    fun sans_droit_sur_le_calendrier_la_section_se_replie_sans_erreur() {
        brancher(FauxStructure(statutCalendrier = 403))
        rule.setContent { ThemeScolIA { EcranMesClasses(modele) } }
        attendreTexte("Allemand")
        attendreTexte("Calendrier non disponible.")
    }
}
