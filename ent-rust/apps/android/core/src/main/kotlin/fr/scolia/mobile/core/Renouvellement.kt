package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Renouvellement de rentrée des accords (socle 18, lot FO8) ----------
// Sources : `ent-db/src/accords_fo8.rs` (`PlanRenouvellement`, `RenouvellementAccord`, `ReprendreSaisie`),
// `ent-api/src/accords_s18.rs` (`GET /accords/renouvellement`, `POST /accords/renouvellement/reprendre`). La famille relit le
// texte en vigueur puis reprend, en un geste explicite, ce qu'elle avait **accordé** l'an dernier. Un usage nouveau ou un
// refus n'est jamais repris : le serveur le refuse. La campagne, le suivi et la revue du catalogue restent sur le web (D-003).

@Serializable
data class UsageRenouvellement(
    val code: String,
    val libelle: String,
    /** `a_reprendre` (accordé l'an dernier), `nouveau`, `refuse` ou `valide`. */
    val statut: String = "",
)

@Serializable
data class AccordRenouvellement(
    @SerialName("objet_code") val objetCode: String,
    val libelle: String,
    @SerialName("version_courante") val versionCourante: Int = 1,
    @SerialName("version_precedente") val versionPrecedente: Int? = null,
    @SerialName("texte_precedent") val textePrecedent: String? = null,
    val texte: String = "",
    @SerialName("texte_provisoire") val texteProvisoire: Boolean = false,
    val usages: List<UsageRenouvellement> = emptyList(),
)

@Serializable
data class SujetRenouvellement(
    @SerialName("eleve_id") val eleveId: String? = null,
    val prenom: String = "",
    val accords: List<AccordRenouvellement> = emptyList(),
)

@Serializable
data class CampagneVue(val message: String? = null)

/** `GET /accords/renouvellement`. */
@Serializable
data class PlanRenouvellement(
    val campagne: CampagneVue? = null,
    val sujets: List<SujetRenouvellement> = emptyList(),
)

/** Corps de `POST /accords/renouvellement/reprendre` : `versionVue` est le numéro du texte que la famille vient de lire. */
@Serializable
data class ReprendreBody(
    @SerialName("objet_code") val objetCode: String,
    @SerialName("eleve_id") val eleveId: String? = null,
    @SerialName("version_vue") val versionVue: Int,
    val usages: List<String>,
)

/** Logique d'écran pure (testée hors Android). Le serveur reste la référence pour toute règle. */
object Renouvellement {
    const val CONFIRMATION = "J'ai lu le texte en vigueur et je reprends mes choix de l'an dernier."

    /** Usages que la reprise renouvelle : ceux accordés l'an dernier, jamais un usage nouveau ni un refus. */
    fun usagesAReprendre(a: AccordRenouvellement): List<String> = a.usages.filter { it.statut == "a_reprendre" }.map { it.code }

    fun corps(a: AccordRenouvellement, eleveId: String?) = ReprendreBody(a.objetCode, eleveId, a.versionCourante, usagesAReprendre(a))

    /** Nombre d'accords à reprendre (pastille). */
    fun aRenouveler(p: PlanRenouvellement): Int = p.sujets.sumOf { it.accords.size }

    fun libelleStatut(statut: String) = when (statut) {
        "a_reprendre" -> "Accordé l'an dernier"
        "nouveau" -> "Nouveau : à décider"
        "refuse" -> "Refus maintenu"
        "valide" -> "Encore valable"
        else -> "À vérifier"
    }

    fun intention(c: ReprendreBody) = "renouvellement:${c.objetCode}:${c.eleveId.orEmpty()}:${c.versionVue}:" + c.usages.joinToString(",")

    const val RESULTAT = "Vos choix de l'an dernier sont repris."
}

// ---------- Appels ----------

suspend fun ApiClient.planRenouvellement(): PlanRenouvellement =
    get("/accords/renouvellement", PlanRenouvellement.serializer())

/** `cle` : même clé pour la même reprise tant que l'issue est incertaine (voir `ClesIntention`). */
suspend fun ApiClient.reprendreChoix(corps: ReprendreBody, cle: String? = null): MaDecision =
    post("/accords/renouvellement/reprendre", json.encodeToString(ReprendreBody.serializer(), corps), MaDecision.serializer(), cle = cle)
