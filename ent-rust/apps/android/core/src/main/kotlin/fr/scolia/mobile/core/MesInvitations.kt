package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// ---------- Mes invitations à des événements (lot AN10) : lire et répondre pour soi ----------
// Le serveur décide qui est invité, des places et de la clôture. Aucun cache hors ligne.

@Serializable
data class InvitationRecue(
    val id: String,
    @SerialName("evenement_id") val evenementId: String,
    val titre: String = "",
    val debut: String,
    val lieu: String? = null,
    val message: String? = null,
    /** `invite`, `vient`, `ne_vient_pas` ou `attente`. */
    val etat: String = "invite",
    val accompagnants: Int = 0,
    @SerialName("accompagnants_max") val accompagnantsMax: Int = 0,
    @SerialName("repondre_avant") val repondreAvant: String? = null,
    val close: Boolean = false,
)

@Serializable
data class ReponseEvenement(val vient: Boolean, val accompagnants: Int)

object MesInvitations {
    const val CHEMIN = "/invitations/miennes"
    val MODULE = Module("MES_INVITATIONS", "Mes invitations", 139, "valide")
    val DECLARATION: DeclarationModule = declarer(MODULE) { true }

    fun chemin(id: String) = "/invitations/${ApiClient.seg(id)}/reponse"

    fun etat(e: String): String = when (e) {
        "invite" -> "À répondre"
        "vient" -> "Vous venez"
        "ne_vient_pas" -> "Vous ne venez pas"
        "attente" -> "En liste d'attente"
        else -> "Autre"
    }

    private val MOMENT = DateTimeFormatter.ofPattern("dd/MM/yyyy 'à' HH:mm")

    /** Heure de Paris ; le texte reçu s'il n'est pas un instant. */
    fun moment(iso: String): String =
        runCatching { MOMENT.format(Instant.parse(iso).atZone(ZoneId.of("Europe/Paris"))) }.getOrDefault(iso)

    /** À répondre d'abord, puis par date de l'événement ; ordre stable. */
    fun ordonner(l: List<InvitationRecue>): List<InvitationRecue> =
        l.sortedWith(compareBy<InvitationRecue> { it.close || it.etat != "invite" }.thenBy { it.debut }.thenBy { it.id })

    /** Nombre d'accompagnants envoyé : borné par le maximum, nul pour un refus. */
    fun reponse(i: InvitationRecue, vient: Boolean, accompagnants: Int) =
        ReponseEvenement(vient, if (vient) accompagnants.coerceIn(0, maxOf(0, i.accompagnantsMax)) else 0)

    fun confirmation(r: ReponseEvenement): String = when {
        !r.vient -> "Répondre que vous ne venez pas ?"
        r.accompagnants == 0 -> "Répondre que vous venez, sans accompagnant ?"
        else -> "Répondre que vous venez avec ${r.accompagnants} accompagnant(s) ?"
    }

    fun intention(id: String, r: ReponseEvenement) = "${famille(id)}${r.vient}:${r.accompagnants}"
    fun famille(id: String) = "mes-invitation:$id:"
}

suspend fun ApiClient.mesInvitations(): List<InvitationRecue> =
    get(MesInvitations.CHEMIN, ListSerializer(InvitationRecue.serializer()))

suspend fun ApiClient.repondreInvitation(id: String, r: ReponseEvenement, cle: String? = null): InvitationRecue =
    post(MesInvitations.chemin(id), json.encodeToString(ReponseEvenement.serializer(), r), InvitationRecue.serializer(), cle = cle)
