package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// ---------- Autorisations et consentements de la famille (socle 18, accords) ----------
// Sources : `ent-db/src/accords.rs` (`MesAccordsSujet`, `MonAccord`, `MonUsage`, `DecisionSaisie`, `MaDecision`),
// `ent-api/src/accords_s18.rs` (`GET /accords/mes`, `POST /accords/decider`, `POST /accords/retirer`). Le décideur ne voit
// que **sa** décision, jamais celle d'un autre responsable (R-FC16) ; le serveur juge la qualité du décideur, la version
// du texte et chaque usage. La rédaction, les usages et les grilles de classe restent sur le web (D-003).

/** Un usage d'un accord (publication de la photo sur le site, sortie…). `maDecision` : `true` accordé, `false` refusé ou retiré, absent = jamais décidé. */
@Serializable
data class MonUsage(
    val code: String,
    val libelle: String,
    @SerialName("ma_decision") val maDecision: Boolean? = null,
    @SerialName("decide_le") val decideLe: String? = null,
    /** Décidé sur l'objet, pas sur cet usage (ajouté depuis) : à renouveler. */
    @SerialName("a_renouveler") val aRenouveler: Boolean = false,
)

@Serializable
data class MonAccord(
    @SerialName("objet_code") val objetCode: String,
    val libelle: String,
    val nature: String = "",
    @SerialName("version_courante") val versionCourante: Int = 1,
    val texte: String = "",
    @SerialName("texte_provisoire") val texteProvisoire: Boolean = false,
    val usages: List<MonUsage> = emptyList(),
    val qualite: String = "",
    @SerialName("preuve_min") val preuveMin: String = "",
    /** Traductions saisies par l'établissement ; `texte` (français) fait foi. */
    val traductions: List<TraductionAccord> = emptyList(),
    @SerialName("langue_preferee") val languePreferee: String? = null,
)

@Serializable
data class TraductionAccord(val langue: String, val texte: String)

/** `POST /accords/signature/preparer` : le document préparé (absent quand un refus complet est enregistré sans signature). */
@Serializable
data class DemandeSignatureAccord(
    @SerialName("demande_id") val demandeId: String? = null,
    val signee: Boolean = false,
    val enregistree: Boolean = false,
)

/** `GET /accords/mes` : les accords d'un sujet (un enfant de la famille, ou la personne elle-même quand `eleveId` est absent). */
@Serializable
data class MesAccordsSujet(
    @SerialName("eleve_id") val eleveId: String? = null,
    val prenom: String = "",
    val accords: List<MonAccord> = emptyList(),
)

@Serializable
data class ChoixUsageBody(val code: String, val accorde: Boolean)

/** Corps de `POST /accords/decider`. */
@Serializable
data class DecisionBody(
    @SerialName("objet_code") val objetCode: String,
    @SerialName("eleve_id") val eleveId: String? = null,
    val usages: List<ChoixUsageBody>,
)

/** Corps de `POST /accords/retirer` : sans `usages`, tout l'accord est retiré. */
@Serializable
data class RetraitBody(
    @SerialName("objet_code") val objetCode: String,
    @SerialName("eleve_id") val eleveId: String? = null,
)

/** Réponse de décision et de retrait : seulement **ma** décision (les usages `[code, bool]` ne sont pas lus). */
@Serializable
data class MaDecision(
    @SerialName("decision_id") val decisionId: String = "",
    val decision: String = "",
    val qualite: String = "",
    val version: Int = 0,
)

/** Logique d'écran pure (testée hors Android). Le serveur reste la référence pour toute règle. */
object Autorisations {
    const val MESSAGE_COUPURE = "La connexion a échoué : votre choix n'est peut-être pas enregistré. Renvoyez-le sans le modifier (il ne sera pas enregistré deux fois) ou rouvrez l'écran pour vérifier."

    const val A_SIGNER = "Le document est prêt : signez-le dans « Documents », puis revenez ici et touchez à nouveau le bouton."

    /** Une preuve S2 se signe avec un document ; les autres accords se répondent directement. */
    fun seSigne(a: MonAccord) = a.preuveMin == "S2"

    /** Langue affichée au départ : celle du compte si le texte existe dans cette langue, sinon le français. */
    fun langueInitiale(a: MonAccord): String = a.languePreferee?.takeIf { l -> a.traductions.any { it.langue == l } } ?: "fr"

    fun texte(a: MonAccord, langue: String): String = a.traductions.firstOrNull { it.langue == langue }?.texte ?: a.texte

    fun nomLangue(code: String): String =
        java.util.Locale.forLanguageTag(code).let { it.getDisplayLanguage(it) }.replaceFirstChar { it.uppercase() }.ifBlank { code }

    /** Choix proposé au départ : ma décision connue ; `null` pour un usage jamais décidé ou à renouveler (il faut décider). */
    fun choixInitial(a: MonAccord): Map<String, Boolean> =
        a.usages.filter { it.maDecision != null && !it.aRenouveler }.associate { it.code to it.maDecision!! }

    /** Tous les usages doivent avoir un choix explicite avant l'envoi (jamais d'accord par défaut). */
    fun complet(a: MonAccord, choix: Map<String, Boolean>): Boolean = a.usages.isNotEmpty() && a.usages.all { it.code in choix }

    /** Rien à envoyer si le choix est identique à ma décision déjà enregistrée. */
    fun modifie(a: MonAccord, choix: Map<String, Boolean>): Boolean =
        a.usages.any { choix[it.code] != it.maDecision || it.aRenouveler }

    fun corps(a: MonAccord, eleveId: String?, choix: Map<String, Boolean>) =
        DecisionBody(a.objetCode, eleveId, a.usages.filter { it.code in choix }.map { ChoixUsageBody(it.code, choix.getValue(it.code)) })

    fun corpsRetrait(a: MonAccord, eleveId: String?) = RetraitBody(a.objetCode, eleveId)

    /** Un retrait n'a de sens que s'il existe un accord donné. */
    fun retraitPossible(a: MonAccord) = a.usages.any { it.maDecision == true }

    fun libelleUsage(u: MonUsage, zone: java.time.ZoneId = java.time.ZoneId.systemDefault()): String = when {
        u.aRenouveler -> "À renouveler"
        u.maDecision == true -> "Accordé" + (u.decideLe?.let { " le ${Individu.dateHeure(it, zone).substringBefore(" à")}" } ?: "")
        u.maDecision == false -> "Refusé" + (u.decideLe?.let { " le ${Individu.dateHeure(it, zone).substringBefore(" à")}" } ?: "")
        else -> "À décider"
    }

    /** Nombre d'usages qui attendent une décision (pastille). */
    fun aDecider(l: List<MesAccordsSujet>): Int = l.sumOf { s -> s.accords.sumOf { a -> a.usages.count { it.maDecision == null || it.aRenouveler } } }

    fun intentionDecider(c: DecisionBody) =
        "accord:${c.objetCode}:${c.eleveId.orEmpty()}:" + c.usages.joinToString(",") { "${it.code}=${it.accorde}" }

    fun intentionRetirer(c: RetraitBody) = "accord-retrait:${c.objetCode}:${c.eleveId.orEmpty()}"

    fun libelleResultat(retrait: Boolean) = if (retrait) "Votre accord est retiré." else "Votre choix est enregistré."
}

// ---------- Appels ----------

/** Prévenir l'établissement sans changer la réponse (FRM-119, FRM-282) : [nature] vaut `erreur` ou `refus`. */
suspend fun ApiClient.signalerAccord(objetCode: String, eleveId: String?, nature: String, cle: String? = null) {
    val corps = buildJsonObject {
        put("objet_code", objetCode)
        eleveId?.let { put("eleve_id", it) }
        put("nature", nature)
    }
    postSansReponse("/accords/mes/signaler", corps.toString(), cle)
}

suspend fun ApiClient.mesAccords(): List<MesAccordsSujet> =
    get("/accords/mes", ListSerializer(MesAccordsSujet.serializer()))

/** `cle` : même clé pour la même décision tant que l'issue est incertaine (voir `ClesIntention`). */
suspend fun ApiClient.deciderAccord(corps: DecisionBody, cle: String? = null): MaDecision =
    post("/accords/decider", json.encodeToString(DecisionBody.serializer(), corps), MaDecision.serializer(), cle = cle)

suspend fun ApiClient.retirerAccord(corps: RetraitBody, cle: String? = null): MaDecision =
    post("/accords/retirer", json.encodeToString(RetraitBody.serializer(), corps), MaDecision.serializer(), cle = cle)

suspend fun ApiClient.preparerSignatureAccord(corps: DecisionBody): DemandeSignatureAccord =
    post("/accords/signature/preparer", json.encodeToString(DecisionBody.serializer(), corps), DemandeSignatureAccord.serializer())

suspend fun ApiClient.conclureSignatureAccord(demandeId: String): MaDecision =
    post(
        "/accords/signature/conclure",
        buildJsonObject { put("demande_id", demandeId) }.toString(),
        MaDecision.serializer(),
    )
