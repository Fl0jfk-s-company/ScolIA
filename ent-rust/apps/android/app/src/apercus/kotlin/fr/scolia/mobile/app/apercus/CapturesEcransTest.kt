package fr.scolia.mobile.app.apercus

import android.app.Application
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import com.github.takahirom.roborazzi.captureRoboImage
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.RacineScolIA
import fr.scolia.mobile.app.ui.ThemeScolIA
import fr.scolia.mobile.core.ApiClient
import fr.scolia.mobile.core.CacheMemoire
import fr.scolia.mobile.core.Capacites
import fr.scolia.mobile.core.Droit
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.LecteurHorsLigne
import fr.scolia.mobile.core.Me
import fr.scolia.mobile.core.Module
import fr.scolia.mobile.core.Rattachement
import fr.scolia.mobile.core.ReponseHttp
import fr.scolia.mobile.core.RequeteHttp
import fr.scolia.mobile.core.Transport
import org.json.JSONObject
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

/**
 * Captures d'écran des écrans principaux de l'appli Android (aucun appareil : Robolectric, rendu natif, JVM).
 *
 * Ce n'est PAS un test de non-régression visuelle : les PNG sont publiés en artefact de CI (`captures-android`) pour
 * être relus à l'œil, parce qu'aucun écran mobile n'a encore été vu sur un appareil. Les réponses du « serveur » sont
 * les fixtures dorées du contrat mobile (`ent-rust/contrat/mobile`, produites par le banc serveur) : mêmes formes
 * JSON que la vraie API, données fictives uniquement.
 *
 * Compilé seulement avec `-Pscolia.captures=true` (voir `app/build.gradle.kts`) : la CI requise n'en dépend pas.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class, qualifiers = "w411dp-h891dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class CapturesEcransTest {
    @get:Rule val rule = createComposeRule()
    private lateinit var modele: AppModele
    private val rattachement = Rattachement("https://lpnb.scolia.fr", "lpnb", "Lycée Pierre Nord")
    private val sortie = File(System.getProperty("scolia.captures.sortie") ?: "build/captures-ecrans")
    private val echecs = mutableListOf<String>()

    @Before
    fun prepare() {
        sortie.mkdirs()
        modele = AppModele(ApplicationProvider.getApplicationContext())
    }

    /** Serveur factice : rejoue les fixtures du contrat mobile par « MÉTHODE /chemin » (segments `{x}` joker). */
    private class ApiFixtures(dossier: File) : Transport {
        private val routes: List<Pair<Regex, String>> = charger(dossier)
        val absentes = sortedSetOf<String>()
        @Volatile var dernierAppel = System.nanoTime()

        override suspend fun executer(requete: RequeteHttp): ReponseHttp {
            dernierAppel = System.nanoTime()
            val chemin = "/" + requete.url.substringAfter("://").substringAfter('/').substringBefore('?')
            val cle = "${requete.methode} $chemin"
            val corps = routes.firstOrNull { it.first.matches(cle) }?.second
            if (corps == null) {
                absentes += cle
                return ReponseHttp(404, """{"error":"fixture absente"}""")
            }
            return ReponseHttp(200, corps)
        }

        companion object {
            private fun charger(dossier: File): List<Pair<Regex, String>> {
                val trouvees = linkedMapOf<String, String>()
                dossier.walkTopDown().filter { it.isFile && it.extension == "json" }.sortedBy { it.path }.forEach { f ->
                    val o = runCatching { JSONObject(f.readText()) }.getOrNull() ?: return@forEach
                    if (!o.has("route") || !o.has("corps") || o.optInt("statut", 0) != 200) return@forEach
                    // La fixture de `/portail/session` montre un ENT pas encore ouvert : elle masquerait tous les écrans.
                    if (o.getString("route") == "GET /portail/session") return@forEach
                    val corps = o.get("corps").toString()
                    trouvees.putIfAbsent(o.getString("route"), corps)
                }
                return trouvees.map { (route, corps) ->
                    val motif = route.split('/').joinToString("/") { if (it.startsWith("{")) "[^/]+" else Regex.escape(it) }
                    Regex(motif) to corps
                }
            }
        }
    }

    private class Persona(val nom: String, val role: String, val droits: List<Droit>, val eleveId: String? = null)

    private val personas = listOf(
        Persona(
            "prof", "prof",
            listOf(
                Droit("absences.lire", "mes_classes"), Droit("appel.faire", "mes_classes"), Droit("notes.saisir", "mes_classes"),
                Droit("cahier.ecrire", "mes_classes"), Droit("discipline.observer", "mes_classes"), Droit("eleves.annuaire", "mes_classes"),
            ),
        ),
        Persona(
            "vie_scolaire", "cpe",
            listOf(
                Droit("appel.verifier", "etablissement"), Droit("absences.lire", "etablissement"), Droit("assiduite.suivre", "etablissement"),
                Droit("assiduite.signaler", "etablissement"), Droit("eleves.annuaire", "etablissement"), Droit("absences.justifier", "etablissement"),
            ),
        ),
        Persona(
            "direction", "direction",
            listOf(
                Droit("appel.verifier", "etablissement"), Droit("absences.lire", "etablissement"), Droit("assiduite.suivre", "etablissement"),
                Droit("eleves.annuaire", "etablissement"), Droit("personnels.annuaire", "etablissement"), Droit("voyages.annuaire", "etablissement"),
                Droit("paie.arreter", "etablissement"), Droit("achats.receptionner", "etablissement"), Droit("violations.declarer", "etablissement"),
            ),
        ),
        Persona("parent", "parent", emptyList()),
        Persona("eleve", "eleve", emptyList(), eleveId = "00000000-0000-4000-8000-000000000003"),
    )

    private fun me(p: Persona, portee: String = "complete") =
        Me("00000000-0000-4000-8000-000000000002", "persona@ent.test", "00000000-0000-4000-8000-000000000001", p.role, p.eleveId, 1, portee, "passkey", "mobile", false)

    private fun afficher() = rule.setContent { ThemeScolIA { RacineScolIA(modele, onDeverrouiller = {}) } }

    private fun capturer(nom: String) {
        rule.onRoot().captureRoboImage(File(sortie, "$nom.png").path)
    }

    /** Laisse arriver les réponses du serveur factice (lectures asynchrones) avant la capture. */
    private fun laisserCharger(api: ApiFixtures) {
        rule.waitForIdle()
        runCatching {
            rule.waitUntil(4_000) { (System.nanoTime() - api.dernierAppel) > 300_000_000L }
        }
        rule.waitForIdle()
    }

    @Test
    fun avant_connexion() {
        afficher()
        rule.waitForIdle()
        capturer("00_rattachement")
    }

    @Test
    fun connexion_et_verrou() {
        val api = ApiFixtures(dossierContrat())
        val client = ApiClient(rattachement.baseUrl, api)
        val lecteur = LecteurHorsLigne(client, CacheMemoire(), { "t" })
        modele.brancherPourTest(rattachement, client, lecteur, EtatConnexion.Deconnecte)
        afficher()
        rule.waitForIdle()
        capturer("01_connexion_passkey")
        rule.onNodeWithText("Pas encore de passkey ? Utiliser mon mot de passe").performClick()
        rule.waitForIdle()
        capturer("02_connexion_mot_de_passe")
    }

    @Test
    fun verrou_et_enrolement() {
        val api = ApiFixtures(dossierContrat())
        val client = ApiClient(rattachement.baseUrl, api, { "jeton-test" })
        val lecteur = LecteurHorsLigne(client, CacheMemoire(), { "t" })
        val p = personas.first()
        val m = me(p)
        modele.brancherPourTest(rattachement, client, lecteur, EtatConnexion.Connecte(m, Capacites.espacePour(m, p.droits)), verrou = true)
        afficher()
        rule.waitForIdle()
        capturer("03_verrou")
    }

    @Test
    fun ecrans_du_professeur() = parcourir(personas[0])

    @Test
    fun ecrans_de_la_vie_scolaire() = parcourir(personas[1])

    @Test
    fun ecrans_de_la_direction() = parcourir(personas[2])

    @Test
    fun ecrans_de_la_famille() = parcourir(personas[3])

    @Test
    fun ecrans_de_l_eleve() = parcourir(personas[4])

    /** Un persona : l'écran d'accueil, puis chaque module que ses droits ouvrent (onglets, puis menu « Plus »). */
    private fun parcourir(p: Persona) {
        val api = ApiFixtures(dossierContrat())
        val client = ApiClient(rattachement.baseUrl, api, { "jeton-test" })
        val lecteur = LecteurHorsLigne(client, CacheMemoire(), { "t" })
        val m = me(p)
        val espace = Capacites.espacePour(m, p.droits)
        modele.brancherPourTest(rattachement, client, lecteur, EtatConnexion.Connecte(m, espace), verrou = false)
        afficher()
        laisserCharger(api)
        for (module in espace.modules) {
            try {
                ouvrir(module, espace.autres.contains(module))
                laisserCharger(api)
                capturer("${p.nom}__${module.name}")
            } catch (e: Throwable) {
                echecs += "${p.nom}/${module.name} : ${e::class.simpleName} ${e.message?.lineSequence()?.take(4)?.joinToString(" ") { it.trim() }}"
            }
        }
        File(sortie, "${p.nom}__routes_sans_fixture.txt").writeText(api.absentes.joinToString("\n", postfix = "\n"))
        File(sortie, "${p.nom}__modules.txt").writeText(espace.modules.joinToString("\n", postfix = "\n") { it.name })
        // Les captures obtenues restent publiées ; on échoue en dernier pour que la CI le dise.
        check(echecs.isEmpty()) { "écrans non capturés : ${echecs.joinToString(" ; ")}" }
    }

    private fun ouvrir(module: Module, dansPlus: Boolean) {
        if (dansPlus) rule.onNodeWithText("Plus").performClick()
        rule.onNodeWithTag("module-${module.name}").performClick()
    }

    private fun dossierContrat(): File {
        val d = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile").canonicalFile
        check(d.isDirectory) { "fixtures du contrat mobile introuvables : $d" }
        return d
    }
}
