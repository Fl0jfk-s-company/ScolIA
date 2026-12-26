package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject

// Socle 51, lot PBA5 : libre-service de l'étudiant boursier (réponse à un justificatif, observations avant la liste CROUS,
// destinataires désignés par l'étudiant majeur). Le serveur juge tout ; la vie scolaire et la direction travaillent sur le web.

@Serializable
data class MaDemandeBourse(
    val id: String,
    val echeance: String,
    val repondue: Boolean,
    @SerialName("reponse_texte") val reponseTexte: String? = null,
    val issue: String? = null,
)

@Serializable
data class MonInformationBourse(
    val id: String,
    val nature: String,
    @SerialName("date_fait") val dateFait: String,
    @SerialName("informe_le") val informeLe: String,
    @SerialName("repondre_avant") val repondreAvant: String,
    val observation: String? = null,
    @SerialName("liste_signee") val listeSignee: Boolean,
)

@Serializable
data class PersonneBourse(
    @SerialName("user_id") val userId: String,
    val nom: String,
    @SerialName("designation_id") val designationId: String? = null,
)

@Serializable
data class MonDossierBourse(
    val boursier: Boolean = false,
    val majeur: Boolean = false,
    val demandes: List<MaDemandeBourse> = emptyList(),
    val informations: List<MonInformationBourse> = emptyList(),
    val personnes: List<PersonneBourse> = emptyList(),
) {
    /** Rien à montrer : ni bourse, ni demande, ni information. */
    val vide: Boolean get() = !boursier && demandes.isEmpty() && informations.isEmpty()
}

object BourseCrous {
    const val CHEMIN = "/postbac/mon-dossier-bourse"

    fun libelleDemande(d: MaDemandeBourse) = when {
        d.issue == "justifie" -> "Absence justifiée"
        d.issue == "non_justifie" -> "Non justifié"
        d.issue != null -> "Sans réponse dans le délai"
        d.repondue -> "Réponse reçue, en cours d'examen"
        else -> "Réponse attendue"
    }

    fun libelleNature(nature: String) = when (nature) {
        "defaut_assiduite" -> "Défaut d'assiduité"
        "abandon" -> "Abandon"
        "reorientation" -> "Réorientation"
        "alternance" -> "Passage en alternance"
        else -> "Absence à un examen"
    }
}

private val reponseAccusee = MapSerializer(String.serializer(), JsonElement.serializer())

private suspend fun ApiClient.gesteBourse(chemin: String, champ: String?, valeur: String?) {
    val corps = buildJsonObject { if (champ != null && valeur != null) put(champ, JsonPrimitive(valeur)) }
    post(chemin, corps.toString(), reponseAccusee)
}

suspend fun ApiClient.monDossierBourse(): MonDossierBourse = get(BourseCrous.CHEMIN, MonDossierBourse.serializer())

suspend fun ApiClient.repondreJustificatifBourse(id: String, texte: String) =
    gesteBourse("${BourseCrous.CHEMIN}/justificatifs/${ApiClient.q(id)}", "texte", texte)

suspend fun ApiClient.observerListeCrous(id: String, texte: String) =
    gesteBourse("${BourseCrous.CHEMIN}/informations/${ApiClient.q(id)}", "texte", texte)

suspend fun ApiClient.designerDestinataireBourse(userId: String) =
    gesteBourse("${BourseCrous.CHEMIN}/designations", "user_id", userId)

suspend fun ApiClient.retirerDestinataireBourse(designation: String) =
    gesteBourse("${BourseCrous.CHEMIN}/designations/${ApiClient.q(designation)}/revoquer", null, null)
