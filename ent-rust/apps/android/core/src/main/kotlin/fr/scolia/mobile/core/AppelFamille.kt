package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Personnel : « Appeler la famille » depuis la fiche élève (socle 4, lot A11) ----------
// Sources : `ent-types/src/dossier_destinataires.rs` (`JoignablesDto`), `ent-api/src/dossier_appel.rs`. Le serveur calcule
// l'ordre, les interdictions et les droits, et peut tracer la consultation : rien n'est chargé sans demande. Numéros : lecture
// directe, jamais gardés sur le téléphone.

@Serializable
data class ContactOrdonne(
    val rang: Int,
    val groupe: String,
    @SerialName("personne_id") val personneId: String,
    val nom: String,
    val relation: String = "",
    val telephone: String? = null,
    @SerialName("telephone_2") val telephone2: String? = null,
    val langue: String? = null,
    val mentions: List<String> = emptyList(),
    val plages: List<String> = emptyList(),
)

@Serializable
data class ContactEcarte(val nom: String, val raison: String)

@Serializable
data class Joignables(
    val motif: String,
    val date: String,
    @SerialName("eleve_majeur") val eleveMajeur: Boolean = false,
    @SerialName("foyer_du_jour_connu") val foyerDuJourConnu: Boolean = false,
    val contacts: List<ContactOrdonne> = emptyList(),
    @SerialName("a_ne_pas_appeler") val aNePasAppeler: List<ContactEcarte> = emptyList(),
    @SerialName("responsables_fermes") val responsablesFermes: Boolean = false,
    @SerialName("contacts_urgence_fermes") val contactsUrgenceFermes: Boolean = false,
)

object AppelFamille {
    const val URGENCE = "urgence"
    const val ABSENCE = "absence"

    fun libelleGroupe(g: String) = when (g) {
        "foyer_du_jour" -> "Foyer du jour"
        "titulaire" -> "Titulaire de l'autorité parentale"
        "contact_urgence" -> "Contact d'urgence"
        else -> "Autre responsable"
    }

    fun detail(c: ContactOrdonne): String = listOfNotNull(
        c.relation.takeIf { it.isNotBlank() },
        libelleGroupe(c.groupe),
        c.langue?.let { "langue : $it" },
    ).joinToString(" · ")

    fun numeros(c: ContactOrdonne): List<String> =
        listOfNotNull(c.telephone, c.telephone2).map { it.trim() }.filter { it.isNotEmpty() }.distinct()

    /** Avertissements à afficher avant la liste, dans l'ordre du web. */
    fun avertissements(j: Joignables): List<String> = listOfNotNull(
        "Élève majeur : vérifiez ce qu'il autorise avant d'informer ses parents, hors urgence.".takeIf { j.eleveMajeur },
        "Résidence de l'élève non renseignée : l'ordre ne tient pas compte du foyer du jour.".takeIf { !j.foyerDuJourConnu },
        "Les responsables ne sont pas ouverts à votre profil.".takeIf { j.responsablesFermes },
        "Les contacts d'urgence ne sont pas ouverts à votre profil.".takeIf { j.contactsUrgenceFermes },
    )

    const val MESSAGE_PERSONNE = "Personne à appeler d'après le dossier : prévenez le secrétariat ou la direction."
}

suspend fun ApiClient.joignables(eleveId: String, motif: String): Joignables =
    get("/dossier/eleves/${ApiClient.seg(eleveId)}/joignables?motif=${ApiClient.q(motif)}", Joignables.serializer())
