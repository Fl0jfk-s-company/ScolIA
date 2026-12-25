package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject

// ---------- Remplacements de surveillants : répondre à une demande ----------
// Sources : `ent-types/src/remplacements_surveillants.rs` et `ent-api` (`/personnels/remplacements-surveillants`). Le mobile
// ne sert qu'à répondre (disponible ou non, créneau par créneau) : créer, choisir et annuler restent sur le web (D-003).
// Rien n'est gardé hors ligne : une réponse envoyée en retard n'aurait plus de sens.

@Serializable
data class ReponseCreneau(
    @SerialName("user_id") val userId: String,
    val nom: String = "",
    val disponible: Boolean,
)

@Serializable
data class CreneauRemplacement(
    val id: String,
    val debut: String,
    val fin: String,
    val retenu: String? = null,
    val reponses: List<ReponseCreneau> = emptyList(),
)

@Serializable
data class DemandeRemplacement(
    val id: String,
    val jour: String,
    val remplace: String,
    val mission: String,
    val lieu: String? = null,
    val limite: String,
    /** `ouverte`, `close` ou `annulee`. */
    val etat: String,
    val invite: Boolean = false,
    val creneaux: List<CreneauRemplacement> = emptyList(),
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide, y compris la clôture des réponses. */
object RemplacementsSurveillants {
    const val CHEMIN = "/personnels/remplacements-surveillants"

    val MODULE = Module("REMPLACEMENTS_SURVEILLANTS", "Remplacements", 164, "absences")

    /** Tout membre du personnel peut être prévenu ; le serveur ne rend que les demandes qui le concernent. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL }

    /** Les demandes où l'on a été prévenu : celles encore ouvertes d'abord, puis par jour. */
    fun miennes(l: List<DemandeRemplacement>): List<DemandeRemplacement> =
        l.filter { it.invite }.sortedWith(compareByDescending<DemandeRemplacement> { it.etat == "ouverte" }.thenBy { it.jour })

    fun titre(d: DemandeRemplacement): String = "${MesMissions.jour(d.jour)} : ${d.mission}"

    fun detail(d: DemandeRemplacement): String =
        listOfNotNull("Remplace ${d.remplace}", d.lieu?.takeIf { it.isNotBlank() }).joinToString(", ")

    fun etat(d: DemandeRemplacement): String = when (d.etat) {
        "ouverte" -> "Ouverte"
        "close" -> "Pourvue"
        else -> "Annulée"
    }

    fun horaire(c: CreneauRemplacement): String = "${c.debut.take(5)} - ${c.fin.take(5)}"

    /** Ma réponse au créneau, `null` si je n'ai pas encore répondu. La gestion voit aussi celles des autres : on les écarte. */
    fun maReponse(c: CreneauRemplacement, moi: String): Boolean? = c.reponses.firstOrNull { it.userId == moi }?.disponible

    fun libelleReponse(r: Boolean?): String = when (r) {
        true -> "Vous êtes disponible"
        false -> "Vous n'êtes pas disponible"
        null -> "Pas encore répondu"
    }
}

// ---------- Appels ----------

suspend fun ApiClient.remplacementsSurveillants(): List<DemandeRemplacement> =
    get(RemplacementsSurveillants.CHEMIN, ListSerializer(DemandeRemplacement.serializer()))

suspend fun ApiClient.repondreRemplacement(demande: String, creneau: String, disponible: Boolean): List<DemandeRemplacement> {
    val corps = buildJsonObject {
        put("reponses", JsonArray(listOf(JsonArray(listOf(JsonPrimitive(creneau), JsonPrimitive(disponible))))))
    }.toString()
    return post("${RemplacementsSurveillants.CHEMIN}/$demande/reponses", corps, ListSerializer(DemandeRemplacement.serializer()))
}
