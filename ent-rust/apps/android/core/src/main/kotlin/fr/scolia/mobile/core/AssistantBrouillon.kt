package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Assistant, message préparé et carte de confirmation (socle 30, CH7a serveur, CH9 appli) ----------
// Sources : `ent-api/src/ia.rs` (`POST /ia/messages/preparer`, `GET /ia/brouillons/{id}`, `POST /ia/brouillons/{id}/confirmer`,
// `POST /ia/brouillons/{id}/abandonner`), `ent-types/src/ia.rs`. L'assistant **rédige**, la personne **relit et confirme** : rien
// n'est envoyé avant la confirmation. L'aperçu est écrit par le serveur. La confirmation d'un message (niveau N3, irréversible)
// demande **le déverrouillage de l'appareil** (empreinte, visage ou code) puis le serveur exige une session ouverte par passkey ;
// la confirmation ne porte aucun paramètre (R-CH18). Si le texte a changé depuis l'aperçu, le serveur refuse et renvoie un nouvel
// aperçu à relire. Jamais en cache.

/** Corps de `POST /ia/messages/preparer` pour un premier message à propos d'un élève (aucune donnée d'élève n'est jointe). */
@Serializable
data class PreparerMessageEleveBody(
    val consigne: String,
    @SerialName("eleve_id") val eleveId: String,
)

@Serializable
data class MessagePrepare(
    @SerialName("brouillon_id") val brouillonId: String,
    val apercu: String = "",
    val mention: String = Assistant.MENTION,
)

@Serializable
data class BrouillonIa(
    val id: String,
    @SerialName("commande_code") val commandeCode: String,
    val niveau: String,
    val etat: String,
    val apercu: String,
    @SerialName("expire_le") val expireLe: String = "",
    val mention: String = Assistant.MENTION,
)

/** `issue` : `execute` ou `refuse_reverification` (avec le nouvel aperçu à relire). */
@Serializable
data class IssueConfirmation(
    val issue: String,
    @SerialName("nouvel_apercu") val nouvelApercu: String? = null,
)

object AssistantMessage {
    const val MAX_CONSIGNE = 4000

    const val NIVEAU_RENFORCE = "N3"

    const val MENTION_CONFIRMATION = "Rien n'est envoyé avant votre confirmation. Un message envoyé ne se reprend pas."
    const val ENVOYE = "Le message est envoyé."
    const val ABANDONNE = "Le brouillon est abandonné : rien n'a été envoyé."
    const val RELIRE = "Le texte a changé depuis l'aperçu : relisez le nouvel aperçu avant de confirmer."
    const val DEVERROUILLAGE_REFUSE = "Le déverrouillage de l'appareil est nécessaire pour envoyer ce message. Rien n'a été envoyé."

    private fun longueur(s: String) = s.codePointCount(0, s.length)

    fun erreurConsigne(consigne: String): String? {
        val c = Assistant.net(consigne)
        if (c.isEmpty()) return "Dites à l'assistant ce que le message doit contenir."
        if (longueur(c) > MAX_CONSIGNE) return "Consigne de $MAX_CONSIGNE caractères au plus."
        return null
    }

    /** Une consigne ne doit contenir aucune donnée d'élève : l'appli le rappelle, le serveur ne joint rien. */
    const val AIDE_CONSIGNE = "L'assistant ne voit aucune donnée de l'ENT : seul ce que vous écrivez ici lui est transmis. N'y mettez ni nom d'élève, ni donnée de santé ; vous les ajouterez en relisant."

    fun corps(eleveId: String, consigne: String) = PreparerMessageEleveBody(Assistant.net(consigne), eleveId)

    /** Le niveau renforcé demande le déverrouillage de l'appareil avant d'appeler le serveur. */
    fun exigeDeverrouillage(b: BrouillonIa) = b.niveau == NIVEAU_RENFORCE

    /** Seul un brouillon proposé peut être confirmé ; les autres états sont définitifs. */
    fun peutConfirmer(b: BrouillonIa) = b.etat == "propose"

    fun libelleEtat(etat: String) = when (etat) {
        "propose" -> "À relire et confirmer"
        "execute" -> "Envoyé"
        "abandonne" -> "Abandonné"
        "expire" -> "Expiré : demandez un nouveau texte"
        "refuse_reverification" -> "À relire : le texte a changé"
        "echec" -> "Non envoyé"
        else -> "En cours"
    }

    fun libelleIssue(i: IssueConfirmation): String = if (i.issue == "execute") ENVOYE else RELIRE
}

suspend fun ApiClient.preparerMessage(corps: PreparerMessageEleveBody): MessagePrepare =
    post("/ia/messages/preparer", json.encodeToString(PreparerMessageEleveBody.serializer(), corps), MessagePrepare.serializer())

suspend fun ApiClient.brouillonIa(id: String): BrouillonIa =
    get("/ia/brouillons/${ApiClient.seg(id)}", BrouillonIa.serializer())

/** Corps vide : aucun paramètre ne se confirme (R-CH18). */
suspend fun ApiClient.confirmerBrouillon(id: String): IssueConfirmation =
    post("/ia/brouillons/${ApiClient.seg(id)}/confirmer", "", IssueConfirmation.serializer())

suspend fun ApiClient.abandonnerBrouillon(id: String) {
    postSansReponse("/ia/brouillons/${ApiClient.seg(id)}/abandonner", "")
}
