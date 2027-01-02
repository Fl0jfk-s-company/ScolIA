package fr.scolia.mobile.app.apercus

import android.app.Application
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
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
    private class ApiFixtures(
        dossier: File,
        extras: Map<String, String> = emptyMap(),
        donnees: List<File> = emptyList(),
        private val panne: Boolean = false,
    ) : Transport {
        // Réponses propres aux essais (écrans sans fixture de contrat), puis données d'essai des captures : elles passent
        // avant les fixtures dorées.
        private val routes: List<Pair<Regex, String>> =
            extras.map { (route, corps) -> motif(route) to corps } + donnees.flatMap { charger(it) } + charger(dossier)
        val absentes = sortedSetOf<String>()
        @Volatile var dernierAppel = System.nanoTime()

        override suspend fun executer(requete: RequeteHttp): ReponseHttp {
            dernierAppel = System.nanoTime()
            val chemin = "/" + requete.url.substringAfter("://").substringAfter('/').substringBefore('?')
            val cle = "${requete.methode} $chemin"
            // État d'erreur : toutes les lectures échouent, sauf de quoi entrer dans l'écran (identité, droits, enfants).
            if (panne && requete.methode == "GET" && SAUF_EN_PANNE.none { chemin.startsWith(it) } && chemin != "/famille/enfants") {
                return ReponseHttp(503, PANNE)
            }
            val corps = routes.firstOrNull { it.first.matches(cle) }?.second
            if (corps == null) {
                absentes += cle
                return ReponseHttp(404, """{"error":"fixture absente"}""")
            }
            return ReponseHttp(200, corps)
        }

        companion object {
            private val SAUF_EN_PANNE = listOf("/auth/", "/roles/")
            private const val PANNE =
                """{"erreur":{"code":"service.indisponible","message":"Service momentanément indisponible. Réessayez dans quelques minutes.","champs":[],"trace":"essai"}}"""

            private fun motif(route: String): Regex =
                Regex(route.split('/').joinToString("/") { if (it.startsWith("{")) "[^/]+" else Regex.escape(it) })

            private fun charger(dossier: File): List<Pair<Regex, String>> {
                val trouvees = linkedMapOf<String, String>()
                dossier.walkTopDown().filter { it.isFile && it.extension == "json" }.sortedBy { it.path }.forEach { f ->
                    val o = runCatching { JSONObject(f.readText()) }.getOrNull() ?: return@forEach
                    if (!o.has("route") || !o.has("corps") || o.optInt("statut", 0) !in 200..299) return@forEach
                    // La fixture de `/portail/session` montre un ENT pas encore ouvert : elle masquerait tous les écrans.
                    if (o.getString("route") == "GET /portail/session") return@forEach
                    val corps = o.get("corps").toString()
                    trouvees.putIfAbsent(o.getString("route"), corps)
                }
                return trouvees.map { (route, corps) -> motif(route) to corps }
            }
        }
    }

    private companion object {
        /** Les écrans ouverts tous les jours, capturés en plus avec des textes longs et en panne. */
        val QUOTIDIEN = setOf(
            "A_FAIRE", "APPEL", "MESSAGERIE", "NOTES", "CANTINE", "REPAS", "PORTE_MONNAIE", "FACTURES", "ABSENCES",
            "MES_ABSENCES", "CDI",
        )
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

    // ---------- Écrans du quotidien : textes longs et état d'erreur ----------

    @Test
    fun quotidien_long_du_professeur() = quotidien(personas[0], "long", panne = false)

    @Test
    fun quotidien_long_de_la_famille() = quotidien(personas[3], "long", panne = false)

    @Test
    fun quotidien_long_de_l_eleve() = quotidien(personas[4], "long", panne = false)

    @Test
    fun quotidien_erreur_du_professeur() = quotidien(personas[0], "erreur", panne = true)

    @Test
    fun quotidien_erreur_de_la_famille() = quotidien(personas[3], "erreur", panne = true)

    @Test
    fun quotidien_erreur_de_l_eleve() = quotidien(personas[4], "erreur", panne = true)

    private fun quotidien(p: Persona, variante: String, panne: Boolean) =
        // En panne, aucune lecture n'aboutit : il n'y a pas de dossier « erreur », seules les données de base servent à entrer.
        parcourir(p, "${variante}__${p.nom}", listOfNotNull(if (panne) null else donnees(variante), donnees("base")), panne, QUOTIDIEN)

    // ---------- Essais après clic des écrans récents (visio, accidents, familles à prévenir, message à tous,
    // assistant, plan de classe, exercices, avenants, appel dicté) ----------

    private val essais = Persona(
        "essais", "prof",
        listOf("appel.faire", "cahier.ecrire", "notes.saisir", "eleves.annuaire").map { Droit(it, "mes_classes") } + listOf(
            "sante.registre.saisir", "sante.premiers_secours", "notifications.avis_voir", "notifications.diffuser",
            "notifications.diffusion.valider", "ia.utiliser",
        ).map { Droit(it, "etablissement") },
    )

    private fun connecter(p: Persona): ApiFixtures {
        val api = ApiFixtures(dossierContrat(), ReponsesEssais.toutes, listOf(donnees("base")))
        val client = ApiClient(rattachement.baseUrl, api, { "jeton-test" })
        val lecteur = LecteurHorsLigne(client, CacheMemoire(), { "t" })
        val m = me(p)
        modele.brancherPourTest(rattachement, client, lecteur, EtatConnexion.Connecte(m, Capacites.espacePour(m, p.droits)), verrou = false)
        afficher()
        laisserCharger(api)
        return api
    }

    private fun photo(nom: String) {
        rule.onAllNodes(isRoot()).onLast().captureRoboImage(File(sortie, "$nom.png").path)
    }

    /** Un scénario : chaque étape faite est photographiée ; une étape impossible est notée et arrête le scénario. */
    private fun scenario(p: Persona, nom: String, module: Module, etapes: List<Pair<String, () -> Unit>>) {
        val api = connecter(p)
        val m = me(p)
        val espace = Capacites.espacePour(m, p.droits)
        var courante = "ouverture"
        try {
            check(module in espace.modules) { "module absent : ${espace.modules.map { it.name }}" }
            ouvrir(module, espace.autres.contains(module))
            laisserCharger(api)
            photo("essai_${nom}_00")
            etapes.forEachIndexed { i, (libelle, geste) ->
                courante = libelle
                geste()
                laisserCharger(api)
                photo("essai_${nom}_%02d_%s".format(i + 1, libelle))
            }
        } catch (e: Throwable) {
            runCatching { photo("essai_${nom}_ECHEC") }
            echecs += "$nom / $courante : ${e::class.simpleName} ${e.message?.lineSequence()?.take(6)?.joinToString(" ") { it.trim() }}"
        }
        File(sortie, "essai_${nom}__bilan.txt").writeText(
            (echecs + api.absentes.map { "sans réponse : $it" }).joinToString("\n", postfix = "\n"),
        )
        check(echecs.isEmpty()) { echecs.joinToString(" ; ") }
    }

    private fun toucher(tag: String) {
        val n = rule.onNodeWithTag(tag)
        runCatching { n.performScrollTo() }
        n.performClick()
    }

    private fun toucherTexte(texte: String) {
        val n = rule.onAllNodesWithText(texte, substring = true).onFirst()
        runCatching { n.performScrollTo() }
        n.performClick()
    }

    private fun saisir(tag: String, texte: String) {
        val n = rule.onNodeWithTag(tag)
        runCatching { n.performScrollTo() }
        n.performTextInput(texte)
    }

    private fun module(nom: String): Module = Capacites.espacePour(me(essais), essais.droits).modules.first { it.name == nom }

    @Test
    fun essai_message_a_tous() = scenario(
        essais, "message", module("MESSAGE_A_TOUS"),
        listOf(
            "saisie" to {
                saisir("diffusion-titre", "Réunion de rentrée")
                saisir("diffusion-texte", "La réunion de rentrée des familles de 6e aura lieu lundi à 18 h en salle polyvalente.")
            },
            "apercu" to { toucher("diffusion-apercu") },
            "confirmation" to { toucher("diffusion-confirmer") },
        ),
    )

    @Test
    fun essai_familles() = scenario(essais, "familles", module("FAMILLES_A_PREVENIR"), emptyList())

    @Test
    fun essai_visio() = scenario(essais, "visio", module("VISIO"), emptyList())

    @Test
    fun essai_accident() = scenario(
        essais, "accident", module("ACCIDENT_ELEVE"),
        listOf(
            "recherche" to {
                saisir("accident-recherche", "Po")
                toucher("accident-chercher")
            },
            "formulaire" to { toucherTexte("Lina Durand") },
            "rempli" to {
                saisir("accident-lieu", "Gymnase")
                saisir("accident-circonstances", "Chute pendant le cours de sport.")
            },
            "envoi" to { toucher("accident-envoyer") },
        ),
    )

    @Test
    fun essai_assistant_suite() = scenario(
        essais, "suite", module("ASSISTANT_IA"),
        listOf(
            "liste" to { toucher("ia-aller-suite") },
        ),
    )

    @Test
    fun essai_plan_de_classe() = scenario(
        essais, "plan", module("PLAN_CLASSE"),
        listOf(
            "grille" to { toucher("cours-c1") },
            "choix" to { toucher("place-1-1") },
            "deplace" to { toucher("place-2-3") },
        ),
    )

    @Test
    fun essai_appel_dicte() = scenario(
        personas[0], "dictee", Capacites.espacePour(me(personas[0]), personas[0].droits).modules.first { it.name == "APPEL" },
        listOf(
            "appel" to { toucherTexte("Faire l'appel") },
            "ouvert" to { toucher("dictee-ouvrir") },
            "lu" to {
                saisir("dictee-phrase", "tous présents sauf Léo en retard de dix minutes")
                toucher("dictee-lire")
            },
        ),
    )

    @Test
    fun essai_exercices() = scenario(
        personas[4], "exercices", Capacites.espacePour(me(personas[4]), personas[4].droits).modules.first { it.name == "AGENDA" },
        listOf(
            "liste" to { toucher("exercices-t1") },
            "passation" to { toucher("exercice-x1") },
        ),
    )

    @Test
    fun essai_avenants() = scenario(
        personas[3], "avenants",
        Capacites.espacePour(me(personas[3]), personas[3].droits).modules.first { it.name == "CONVENTIONS_STAGE" },
        listOf("formulaire" to { toucher("avenant-ouvrir") }),
    )

    /** Un persona : l'écran d'accueil, puis chaque module que ses droits ouvrent (onglets, puis menu « Plus »). */
    private fun parcourir(
        p: Persona,
        prefixe: String = p.nom,
        dossiers: List<File> = listOf(donnees("base")),
        panne: Boolean = false,
        seulement: Set<String>? = null,
    ) {
        val api = ApiFixtures(dossierContrat(), donnees = dossiers, panne = panne)
        val client = ApiClient(rattachement.baseUrl, api, { "jeton-test" })
        val lecteur = LecteurHorsLigne(client, CacheMemoire(), { "t" })
        val m = me(p)
        val espace = Capacites.espacePour(m, p.droits)
        modele.brancherPourTest(rattachement, client, lecteur, EtatConnexion.Connecte(m, espace), verrou = false)
        afficher()
        laisserCharger(api)
        for (module in espace.modules.filter { seulement == null || it.name in seulement }) {
            try {
                ouvrir(module, espace.autres.contains(module))
                laisserCharger(api)
                capturer("${prefixe}__${module.name}")
            } catch (e: Throwable) {
                echecs += "${p.nom}/${module.name} : ${e::class.simpleName} ${e.message?.lineSequence()?.take(4)?.joinToString(" ") { it.trim() }}"
            }
        }
        File(sortie, "${prefixe}__routes_sans_fixture.txt").writeText(api.absentes.joinToString("\n", postfix = "\n"))
        File(sortie, "${prefixe}__modules.txt").writeText(espace.modules.joinToString("\n", postfix = "\n") { it.name })
        // Les captures obtenues restent publiées ; on échoue en dernier pour que la CI le dise.
        check(echecs.isEmpty()) { "écrans non capturés : ${echecs.joinToString(" ; ")}" }
    }

    private fun ouvrir(module: Module, dansPlus: Boolean) {
        if (dansPlus) rule.onNodeWithText("Plus").performClick()
        val entree = rule.onNodeWithTag("module-${module.name}")
        // Le menu « Plus » est plus haut que l'écran : sans défilement, le clic tombe à côté.
        if (dansPlus) entree.performScrollTo()
        entree.performClick()
    }

    /** Données d'essai partagées avec l'iPhone (`ent-rust/apps/captures`, voir `generer.py`). */
    private fun donnees(variante: String): File {
        val d = File(dossierContrat(), "../../apps/captures/$variante").canonicalFile
        check(d.isDirectory) { "données des captures introuvables : $d" }
        return d
    }

    private fun dossierContrat(): File {
        val d = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile").canonicalFile
        check(d.isDirectory) { "fixtures du contrat mobile introuvables : $d" }
        return d
    }
}
