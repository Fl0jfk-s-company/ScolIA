package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// ---------- Inclusion (socle 35, lot IN10b) ----------
// Sources : `ent-db/src/inclusion_in3b.rs` (`EleveAmenage`) et `inclusion_in5a.rs` (`MaConvocation`). Même règle que l'IN10a :
// le serveur décide de tout, ces données sont de la santé indirecte (jamais de cache hors ligne : préfixe `/inclusion/`,
// jamais dans les journaux). Aucune route ajoutée (`docs/socles/35_INCLUSION_IN10B_LIVRAISON.md`).

/** `GET /inclusion/mes-eleves-amenages` : un élève de mes classes qui a des mesures en vigueur ; `lu` : j'ai accusé lecture. */
@Serializable
data class EleveAmenage(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val classe: String? = null,
    val mesures: List<MesureServie> = emptyList(),
    val lu: Boolean = false,
)

/** Décision du relevé codé d'une réunion diffusée (jamais le compte rendu). */
@Serializable
data class DecisionConvocation(
    val decision: String,
    @SerialName("mesure_code") val mesureCode: String? = null,
    @SerialName("mesure_libelle") val mesureLibelle: String? = null,
)

/** Texte générique validé de la convocation dans la langue demandée (aucune donnée d'élève dedans). */
@Serializable
data class ModeleTraduit(
    val id: String,
    val code: String,
    val langue: String,
    val version: Int = 1,
    val texte: String,
    @SerialName("valide_le") val valideLe: String = "",
)

/** `GET /inclusion/mes-convocations` : `jour` au format `AAAA-MM-JJ`, `heure` `HH:MM:SS`. */
@Serializable
data class MaConvocation(
    @SerialName("reunion_id") val reunionId: String,
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val nature: String,
    val jour: String,
    val heure: String? = null,
    val lieu: String? = null,
    val statut: String,
    val qualite: String,
    val releve: List<DecisionConvocation>? = null,
    @SerialName("modele_traduit") val modeleTraduit: ModeleTraduit? = null,
    @SerialName("accuse_convocation") val accuseConvocation: Boolean = false,
    @SerialName("accuse_releve") val accuseReleve: Boolean = false,
)

/** Logique d'écran pure du lot IN10b (testée hors Android). Aucune règle métier : le serveur valide. */
object InclusionIn10b {
    /** Droit qui ouvre la liste du professeur ; le serveur reste juge (403 : « information non disponible »). */
    const val ACTION_LISTE_PROFESSEUR = "amenagements.lire"

    /** Mention obligatoire quand un texte traduit est affiché : la convocation française est la référence. */
    const val MENTION_TRADUCTION = "Traduction indicative : seul le texte français fait foi."

    /**
     * Langue à demander pour le modèle traduit : la langue de l'interface si ce n'est pas le français et si elle est bien
     * formée (2 ou 3 lettres minuscules). Sinon `null` : on n'envoie rien, l'appli garde la langue de l'établissement.
     */
    fun langueDemandee(langueInterface: String?): String? {
        val l = langueInterface?.trim()?.lowercase() ?: return null
        if (l == "fr" || l.length !in 2..3 || !l.all { it in 'a'..'z' }) return null
        return l
    }

    fun libelleNature(nature: String): String = when (nature) {
        "equipe_educative" -> "Équipe éducative"
        "ess" -> "Équipe de suivi de la scolarisation"
        "suivi" -> "Réunion de suivi"
        "bilan" -> "Bilan"
        else -> "Réunion"
    }

    fun libelleStatut(statut: String): String = when (statut) {
        "planifiee" -> "Prévue"
        "tenue" -> "Tenue"
        "annulee" -> "Annulée"
        else -> statut
    }

    fun libelleQualite(qualite: String): String = when (qualite) {
        "famille" -> "Responsable légal"
        "eleve" -> "Élève"
        else -> "Invité"
    }

    fun libelleDecision(d: DecisionConvocation): String {
        val mesure = d.mesureLibelle ?: d.mesureCode
        return when (d.decision) {
            "mesure_ajoutee" -> if (mesure != null) "Mesure ajoutée : $mesure" else "Mesure ajoutée"
            "mesure_retiree" -> if (mesure != null) "Mesure retirée : $mesure" else "Mesure retirée"
            "demande_mdph" -> "Demande à la MDPH"
            "orientation" -> "Orientation"
            "autre" -> "Autre décision"
            else -> d.decision
        }
    }

    /** « 12/01/2027 à 14 h 30 » ou « 12/01/2027 » ; format inattendu rendu tel quel. */
    fun quand(c: MaConvocation, dateFr: (String) -> String): String =
        dateFr(c.jour) + (c.heure?.let { " à ${Inclusion.heure(it)}" } ?: "")

    /** Le texte traduit n'est montré que s'il vient bien de la langue demandée (défense contre un modèle d'une autre langue). */
    fun traductionAffichable(c: MaConvocation, langue: String?): ModeleTraduit? =
        c.modeleTraduit?.takeIf { langue != null && it.langue.lowercase() == langue && it.texte.isNotBlank() }

    /** Les non lus d'abord (le serveur les rend déjà ainsi) : ordre stable, utilisé pour le résumé « n à ouvrir ». */
    fun aOuvrir(liste: List<EleveAmenage>): Int = liste.count { !it.lu }

    fun nomComplet(e: EleveAmenage): String = "${e.prenom} ${e.nom}"
}

// ---------- Appels ----------

/** Professeur : élèves de mes classes ayant des mesures en vigueur. Lecture tracée par élève : jamais de rafraîchissement automatique. */
suspend fun ApiClient.mesElevesAmenages(): List<EleveAmenage> =
    get("/inclusion/mes-eleves-amenages", ListSerializer(EleveAmenage.serializer()))

/** Famille et élève : convocations aux réunions ; `langue` (voir [InclusionIn10b.langueDemandee]) ajoute le modèle traduit s'il existe. */
suspend fun ApiClient.mesConvocations(langue: String? = null): List<MaConvocation> =
    get(
        "/inclusion/mes-convocations" + (langue?.let { "?langue=${ApiClient.q(it)}" } ?: ""),
        ListSerializer(MaConvocation.serializer()),
    )

/** « J'ai bien reçu » : [objet] vaut `convocation` ou `releve` (le second seulement une fois le relevé diffusé). */
suspend fun ApiClient.accuserConvocation(reunionId: String, objet: String, cle: String? = null) {
    postSansReponse(
        "/inclusion/mes-convocations/${ApiClient.seg(reunionId)}/accuse",
        buildJsonObject { put("objet", objet) }.toString(),
        cle,
    )
}
