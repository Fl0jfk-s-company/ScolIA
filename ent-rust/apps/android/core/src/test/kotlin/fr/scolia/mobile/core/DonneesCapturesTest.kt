package fr.scolia.mobile.core

import kotlinx.serialization.KSerializer
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.io.File
import kotlin.test.Test
import kotlin.test.assertTrue
import kotlin.test.fail

/**
 * Les données d'essai des captures (`ent-rust/apps/captures`) doivent se décoder : une forme fausse donnerait un écran
 * d'erreur dans les captures, qu'on prendrait pour un défaut de l'appli.
 */
class DonneesCapturesTest {
    private val json = Json { ignoreUnknownKeys = true }

    private val formes: Map<String, KSerializer<*>> = mapOf(
        "GET /portail/langue" to Dictionnaire.serializer(),
        "GET /afaire" to AFaireListe.serializer(),
        "GET /afaire/files" to MesFilesAFaire.serializer(),
        "GET /menus-cantine" to ListSerializer(MenuCantine.serializer()),
        "GET /eleves/{id}/repas/calendrier" to ListSerializer(JourRepas.serializer()),
        "GET /eleves/{id}/repas/jours" to ListSerializer(JoursRepasEleve.serializer()),
        "GET /repas/mon-repas" to ListSerializer(MonRepas.serializer()),
        "GET /paiements/mon-porte-monnaie" to ListSerializer(MonPorteMonnaie.serializer()),
        "GET /finances/famille" to EspaceFinancesFamille.serializer(),
        "GET /finances/famille/accord-credit" to ListSerializer(AccordCredit.serializer()),
        "GET /cdi/moi/places" to ListSerializer(PlaceCdi.serializer()),
        "GET /cdi/infos" to InfosCdi.serializer(),
        "GET /cdi/pret-mobile" to ReglagePretMobileCdi.serializer(),
        "GET /cdi/enfants/{id}/retards" to ListSerializer(String.serializer()),
        "GET /cdi/moi/prets" to MesPretsCdi.serializer(),
        "GET /cdi/notices" to ListSerializer(NoticeCdi.serializer()),
        "GET /internat/eleves/{id}/absences" to ListSerializer(AbsenceInternat.serializer()),
        "GET /personnels/absences/mes-sollicitations" to ListSerializer(SollicitationCours.serializer()),
    )

    @Test
    fun chaque_donnee_d_essai_se_decode() {
        val racine = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile", "../../apps/captures")
        val fichiers = racine.walkTopDown().filter { it.extension == "json" }.toList()
        assertTrue(fichiers.size > 20, "données des captures introuvables : ${racine.absolutePath}")
        for (f in fichiers) {
            val o = json.parseToJsonElement(f.readText()).jsonObject
            val route = o.getValue("route").jsonPrimitive.content
            // Les versions longues d'écrans déjà couverts par le contrat gardent la forme de la fixture dorée.
            val forme = formes[route] ?: if (f.parentFile.name == "long") continue else fail("forme inconnue pour $route (${f.name})")
            json.decodeFromJsonElement(forme, o.getValue("corps"))
        }
    }
}
