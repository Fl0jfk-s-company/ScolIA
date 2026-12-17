package fr.scolia.mobile.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.io.File
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlin.test.fail

/**
 * Contrat d'un module mobile : ses fixtures vivent dans `contrat/mobile/<module>/<cas>.json` (forme `{route, statut, corps}`,
 * produites par le banc serveur) et ses routes dans `routes.d/<module>.txt`. Ce banc commun joue chaque fixture avec la vraie
 * méthode du client, vérifie la route appelée (celle de la fixture, et présente dans la liste blanche `routes.txt` + `routes.d/`)
 * et refuse une fixture sans cas ou un cas sans fixture. Un module neuf n'ajoute que **son** test : aucune table commune à modifier.
 */
object ContratModule {
    private val lecteur = Json { ignoreUnknownKeys = true }

    val racine: File = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile").canonicalFile

    private class ServeurUnique(private val statut: Int, private val corps: String) : Transport {
        val recues = mutableListOf<RequeteHttp>()
        override suspend fun executer(requete: RequeteHttp): ReponseHttp {
            recues += requete
            return ReponseHttp(statut, corps)
        }
    }

    fun gabaritVersRegex(route: String): Regex {
        val (methode, gabarit) = route.split(" ", limit = 2)
        return Regex(
            "^$methode " + gabarit.split("/").joinToString("/") { seg ->
                if (seg.startsWith("{") && seg.endsWith("}")) "[^/?]+" else Regex.escape(seg)
            } + "(\\?.*)?$",
        )
    }

    /** Joue chaque fixture de `module` avec le cas qui la consomme ; échoue avec la liste complète des écarts. */
    suspend fun verifier(module: String, cas: Map<String, suspend (ApiClient) -> Unit>) {
        val dossier = File(racine, module)
        assertTrue(dossier.isDirectory, "dossier des fixtures introuvable : $dossier")
        val fixtures = dossier.listFiles { f -> f.extension == "json" }.orEmpty().sortedBy { it.name }
        val liste = ContratListes.lignes(racine, "routes").map(::gabaritVersRegex)
        val echecs = mutableListOf<String>()
        for (f in fixtures) {
            val nom = f.nameWithoutExtension
            val appel = cas[nom]
            if (appel == null) {
                echecs += "$module/$nom : fixture sans cas"
                continue
            }
            val brut = lecteur.parseToJsonElement(f.readText()).jsonObject
            val statut = brut.getValue("statut").jsonPrimitive.int
            val corps = brut["corps"]?.let { if (it is JsonNull) "" else it.toString() } ?: ""
            val route = brut.getValue("route").jsonPrimitive.content
            val serveur = ServeurUnique(statut, corps)
            try {
                appel(ApiClient(FauxServeur.BASE, serveur, { "jeton" }, appli = "android/1.4.2 (build 142)", nouvelleCle = { "cle-contrat" }))
            } catch (e: Exception) {
                echecs += "$module/$nom : réponse non décodée (${e::class.simpleName}: ${e.message})"
                continue
            }
            val r = serveur.recues.singleOrNull()
            if (r == null) {
                echecs += "$module/$nom : ${serveur.recues.size} requêtes au lieu d'une"
                continue
            }
            val ligne = "${r.methode} ${r.url.removePrefix(FauxServeur.BASE)}"
            if (!gabaritVersRegex(route).matches(ligne)) echecs += "$module/$nom : le client appelle $ligne alors que la fixture vient de $route"
            if (liste.none { it.matches(ligne) }) echecs += "$module/$nom : $ligne hors de la liste blanche (routes.txt, routes.d)"
        }
        for (nom in cas.keys - fixtures.map { it.nameWithoutExtension }.toSet()) echecs += "$module/$nom : cas sans fixture"
        if (echecs.isNotEmpty()) fail("contrat mobile rompu côté Kotlin :\n  " + echecs.joinToString("\n  "))
        assertEquals(cas.keys, fixtures.map { it.nameWithoutExtension }.toSet())
    }
}
