package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// Invitations à un événement : l'équipe suit les réponses et publie ou clôt la page. Les familles répondent sans compte
// sur la page publique ; création, liste d'invités et export restent sur le web (D-003). Le serveur décide des droits.

@Serializable
data class ReglagesInvitation(val titre: String, val lieu: String = "", val debut: String)

@Serializable
data class Invitation(
    val id: String,
    val slug: String,
    /** `brouillon`, `publie` ou `clos`. */
    val statut: String,
    val reglages: ReglagesInvitation,
    val invites: Long,
    val oui: Long,
    val non: Long,
    val personnes: Long,
)

@Serializable
data class ReponseInvitation(
    val id: String,
    val prenom: String,
    val nom: String,
    val classe: String = "",
    val presence: Boolean,
    val personnes: Int,
)

@Serializable
data class InviteInvitation(val id: String, val prenom: String, val nom: String, val classe: String = "", val presence: Boolean? = null)

@Serializable
data class DetailInvitation(
    val evenement: Invitation,
    val invites: List<InviteInvitation> = emptyList(),
    val reponses: List<ReponseInvitation> = emptyList(),
)

@Serializable
data class StatutInvitationBody(@SerialName("statut") val statut: String)

suspend fun ApiClient.invitations(): List<Invitation> = get("/invitations-evenements", ListSerializer(Invitation.serializer()))

suspend fun ApiClient.invitation(id: String): DetailInvitation =
    get("/invitations-evenements/${ApiClient.seg(id)}", DetailInvitation.serializer())

suspend fun ApiClient.statutInvitation(id: String, statut: String) {
    postSansReponse("/invitations-evenements/${ApiClient.seg(id)}/statut", json.encodeToString(StatutInvitationBody.serializer(), StatutInvitationBody(statut)))
}

object Invitations {
    val MODULE = Module("INVITATIONS", "Invitations", 168, "valide")

    val DECLARATION: DeclarationModule = declarer(MODULE, 16) { c ->
        c.profil == Profil.PERSONNEL && (c.a("agenda.evenements.publier") || c.a("inscriptions.gerer"))
    }

    fun statut(s: String): String = when (s) {
        "brouillon" -> "Brouillon"
        "publie" -> "Publié"
        "clos" -> "Réponses closes"
        else -> "Autre"
    }

    fun bilan(e: Invitation): String = "${e.oui} oui, ${e.non} non, ${e.personnes} personne(s) attendue(s)"

    /** Geste proposé selon l'état : (statut demandé, libellé). */
    fun geste(statut: String): Pair<String, String> = if (statut == "publie") "clos" to "Clore les réponses" else "publie" to "Publier la page"
}
