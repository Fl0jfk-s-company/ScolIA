package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// ---------- Gestes sur une conversation (socle 16) : signaler, couper les avis, corriger, retirer, signer un mot ----------
// Mêmes routes que le web (`ent-web-api/src/messagerie_actions.rs`). Le serveur décide des droits et des délais.

@Serializable
data class SignalementPose(@SerialName("fil_gele") val filGele: Boolean = false, val rappel: String? = null)

@Serializable
data class MotCarnet(
    @SerialName("message_id") val messageId: String,
    @SerialName("fil_id") val filId: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("type_mot") val typeMot: String,
    val corps: String,
    @SerialName("cree_le") val creeLe: String,
    @SerialName("signature_requise") val signatureRequise: Boolean = false,
    @SerialName("signature_complete") val signatureComplete: Boolean = false,
    @SerialName("signe_par_moi") val signeParMoi: Boolean = false,
)

object MessagerieGestes {
    /** Texte que le serveur met à la place d'un message retiré : plus aucun geste dessus. */
    const val MESSAGE_RETIRE = "Message retiré par son auteur."
    const val FIL_FERME = "Cette conversation est fermée aux réponses pour le moment."
    const val DANGER = "La direction est prévenue. En cas de danger immédiat, appelez le 17 ou le 112."

    val MOTIFS = listOf(
        "harcelement" to "Harcèlement",
        "maltraitance" to "Maltraitance ou danger pour un enfant",
        "menace" to "Menace",
        "injure" to "Injure",
        "autre" to "Autre",
    )

    fun annonceSignalement(p: SignalementPose): String = buildString {
        append("Signalement enregistré, la direction est prévenue.")
        if (p.filGele) append(" La conversation est conservée en l'état.")
        p.rappel?.let { append(" Vous pouvez aussi appeler le $it.") }
    }

    fun peutGerer(auteurUserId: String, corps: String, moi: String): Boolean = auteurUserId == moi && corps != MESSAGE_RETIRE

    fun libelleType(code: String): String = when (code) {
        "information" -> "Information"
        "observation" -> "Observation"
        "oubli" -> "Oubli"
        "retard" -> "Retard"
        "demande_rdv" -> "Demande de rendez-vous"
        "autorisation" -> "Autorisation"
        else -> "Mot"
    }

    /** Les mots qui attendent la signature de cette personne, les plus anciens d'abord. */
    fun aSigner(mots: List<MotCarnet>): List<MotCarnet> =
        mots.filter { it.signatureRequise && !it.signatureComplete && !it.signeParMoi }.sortedBy { it.creeLe }
}

private fun corpsJson(cle: String, valeur: String) = buildJsonObject { put(cle, valeur) }.toString()

suspend fun ApiClient.signalerConversation(filId: String, motif: String, cle: String? = null): SignalementPose =
    post("/messagerie/fils/${ApiClient.seg(filId)}/signalements", corpsJson("motif", motif), SignalementPose.serializer(), cle = cle)

/** Signale un message précis d'une conversation (le serveur gèle le fil si le motif l'exige). */
suspend fun ApiClient.signalerMessage(filId: String, messageId: String, motif: String, cle: String? = null): SignalementPose =
    post(
        "/messagerie/fils/${ApiClient.seg(filId)}/signalements",
        buildJsonObject { put("message_id", messageId); put("motif", motif) }.toString(),
        SignalementPose.serializer(),
        cle = cle,
    )

suspend fun ApiClient.muetConversation(filId: String, muet: Boolean, cle: String? = null) =
    postSansReponse("/messages/fils/${ApiClient.seg(filId)}/muet", buildJsonObject { put("muet", muet) }.toString(), cle)

suspend fun ApiClient.corrigerMessage(messageId: String, corps: String, cle: String? = null) =
    postSansReponse("/messagerie/messages/${ApiClient.seg(messageId)}/corriger", corpsJson("corps", corps), cle)

suspend fun ApiClient.retirerMessage(messageId: String, cle: String? = null) =
    postSansReponse("/messagerie/messages/${ApiClient.seg(messageId)}/retirer", "{}", cle)

suspend fun ApiClient.carnetEleve(eleveId: String): List<MotCarnet> =
    get("/eleves/${ApiClient.seg(eleveId)}/carnet-messagerie", ListSerializer(MotCarnet.serializer()))

suspend fun ApiClient.signerMot(messageId: String, cle: String? = null): JsonElement =
    post("/messages/mots/${ApiClient.seg(messageId)}/signer", "{}", JsonElement.serializer(), cle = cle)
