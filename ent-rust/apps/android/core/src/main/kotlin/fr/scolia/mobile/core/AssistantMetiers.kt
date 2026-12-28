package fr.scolia.mobile.core

import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// L'assistant par domaine (`/ia/metiers`) : la liste vient du serveur (droits, ouverture par l'établissement), aucune fonction n'est
// écrite en dur dans l'appli. Une fonction demande au plus un choix (élève, boîte) et un texte. Rien n'est gardé sur l'appareil.

@Serializable
data class MetierIa(
    val code: String,
    val domaine: String = "",
    val libelle: String = "",
    val description: String = "",
    val cible: String = "aucune",
    val saisie: String? = null,
    @kotlinx.serialization.SerialName("avec_modele") val avecModele: Boolean = false,
)

@Serializable
data class ChoixMetierIa(val id: String, val libelle: String = "")

@Serializable
data class DemandeMetierIaBody(val cible: String? = null, val texte: String = "")

object AssistantMetiers {
    /** Les fonctions regroupées par domaine, dans l'ordre reçu. */
    fun parDomaine(l: List<MetierIa>): List<Pair<String, List<MetierIa>>> = l.groupBy { it.domaine }.map { it.key to it.value }

    /** La recherche d'élève demande au moins deux caractères ; une boîte se liste d'emblée. */
    fun chercheChoix(m: MetierIa, recherche: String): Boolean = when (m.cible) {
        "boite" -> true
        "eleve" -> recherche.trim().length >= 2
        else -> false
    }

    /** La demande prête à partir, ou `null` si le choix ou le texte manque (ou dépasse la limite). */
    fun demande(m: MetierIa, cible: String?, texte: String): DemandeMetierIaBody? {
        if (m.cible != "aucune" && cible == null) return null
        val t = texte.trim()
        if (m.saisie != null && t.isEmpty()) return null
        if (t.length > AssistantIa.TEXTE_MAX) return null
        return DemandeMetierIaBody(if (m.cible == "aucune") null else cible, if (m.saisie == null) "" else t)
    }
}

suspend fun ApiClient.metiersIa(): List<MetierIa> = get("/ia/metiers", ListSerializer(MetierIa.serializer()))

suspend fun ApiClient.choixMetierIa(code: String, recherche: String): List<ChoixMetierIa> =
    get("/ia/metiers/${ApiClient.seg(code)}/choix?q=${ApiClient.q(recherche)}", ListSerializer(ChoixMetierIa.serializer()))

suspend fun ApiClient.lancerMetierIa(code: String, demande: DemandeMetierIaBody, cle: String? = null): ReponseTacheIa =
    post("/ia/metiers/${ApiClient.seg(code)}", json.encodeToString(DemandeMetierIaBody.serializer(), demande), ReponseTacheIa.serializer(), cle = cle)
