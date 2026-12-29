package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/**
 * « Fiche d'urgence » (socle 34, SAN-307) : qui appeler et quoi surveiller, tout de suite. Chaque ouverture exige un motif, est
 * journalisée et signalée à l'infirmerie. Donnée de santé : **jamais** gardée sur le téléphone, ni en mémoire après fermeture.
 * Sources : `ent-db/src/sante_s1.rs`, `sante_acc.rs`. Miroir : `FicheUrgenceEleve.swift`.
 */
object FicheUrgenceEleve {
    val MODULE = Module("FICHE_URGENCE", "Fiche d'urgence", 239, "alerte")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("sante.urgence.ouvrir") }

    val MOTIFS = listOf(
        "malaise" to "Malaise",
        "blessure" to "Blessure",
        "crise" to "Crise",
        "evacuation" to "Évacuation",
        "recherche_famille" to "Joindre la famille",
        "autre_urgence" to "Autre urgence",
    )

    const val AVERTISSEMENT = "Cet accès est enregistré avec son motif et l'infirmerie en est informée. Ouvrez la fiche seulement en cas d'urgence."
    const val MESSAGE_COUPURE = "Pas de réseau : appelez le 15, puis l'accueil de l'établissement."

    /** Lien d'un responsable (code du serveur) en clair ; un contact est saisi en texte libre et reste tel quel. */
    fun libelleRelation(relation: String) = when (relation) {
        "mere" -> "Mère"
        "pere" -> "Père"
        "tuteur" -> "Tuteur"
        "autre" -> "Autre responsable"
        else -> relation
    }

    /** Le refus est écrit en toutes lettres : on ne remet pas un élève à quelqu'un sur un oubli de lecture. */
    fun detailPersonne(p: PersonneAPrevenir): String =
        "${p.nom} · ${libelleRelation(p.relation)} · ${if (p.peutRecuperer) "peut venir le chercher" else "ne peut pas venir le chercher"}"

    /** Numéro composable : chiffres et « + » seulement ; `null` s'il n'en reste pas assez. */
    fun composable(telephone: String): String? =
        telephone.filter { it.isDigit() || it == '+' }.takeIf { it.length >= 3 }
}

@Serializable
data class PersonneAPrevenir(
    val nom: String,
    val relation: String,
    val telephone: String? = null,
    @SerialName("telephone_2") val telephone2: String? = null,
    @SerialName("peut_recuperer") val peutRecuperer: Boolean = false,
)

@Serializable
data class ConsigneSante(val libelle: String)

@Serializable
data class FicheUrgenceVue(
    val nom: String,
    val prenom: String,
    val classe: String? = null,
    @SerialName("date_naissance") val dateNaissance: String? = null,
    val responsables: List<PersonneAPrevenir> = emptyList(),
    val contacts: List<PersonneAPrevenir> = emptyList(),
    val contraintes: List<ConsigneSante> = emptyList(),
    @SerialName("trousse_urgence") val trousseUrgence: Boolean = false,
    @SerialName("trousse_lieu") val trousseLieu: String = "",
    @SerialName("consigne_generale") val consigneGenerale: String = "",
    @SerialName("protocole_urgence") val protocoleUrgence: String? = null,
    @SerialName("medecin_nom") val medecinNom: String? = null,
    @SerialName("urgence_tel") val urgenceTel: String? = null,
)

suspend fun ApiClient.ouvrirFicheUrgence(eleveId: String, motif: String): FicheUrgenceVue =
    post("/sante/eleves/${ApiClient.seg(eleveId)}/urgence", """{"motif":"$motif"}""", FicheUrgenceVue.serializer())
