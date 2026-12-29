package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// ---------- Offres de stage, candidatures et avenants (socle 39, lot ST1) : élève et responsables ----------
// Sources : `ent-types/src/stages_offres.rs`, `stages_avenants.rs`. Le dépôt d'une offre et la validation restent sur
// le web (D-003). Rien n'est gardé hors ligne.

@Serializable
data class OffreStage(
    val id: String,
    val intitule: String,
    val organisme: String = "",
    val commune: String? = null,
    val description: String? = null,
    val conditions: String? = null,
    val du: String? = null,
    val au: String? = null,
    val etat: String,
    @SerialName("places_restantes") val placesRestantes: Int = 0,
)

@Serializable
data class CandidatureStage(
    val id: String,
    val intitule: String,
    val organisme: String = "",
    val eleve: String,
    val etat: String,
)

@Serializable
data class AvenantStage(
    val id: String,
    @SerialName("stage_id") val stageId: String,
    val eleve: String,
    val organisme: String? = null,
    @SerialName("nouveau_du") val nouveauDu: String? = null,
    @SerialName("nouveau_au") val nouveauAu: String? = null,
    val motif: String = "",
    val reponse: String? = null,
    val etat: String,
)

@Serializable
data class EleveSuivi(@SerialName("eleve_id") val eleveId: String, val eleve: String)

object OffresStage {
    fun ouvertes(l: List<OffreStage>): List<OffreStage> = l.filter { it.etat == "publiee" && it.placesRestantes > 0 }

    fun detail(o: OffreStage): String = buildList {
        add(o.organisme)
        o.commune?.let { add(it) }
        if (o.du != null && o.au != null) add("du ${MesMissions.jour(o.du)} au ${MesMissions.jour(o.au)}")
        add("${o.placesRestantes} place(s)")
    }.filter { it.isNotEmpty() }.joinToString(" · ")

    fun etatCandidature(etat: String): String = when (etat) {
        "envoyee" -> "Envoyée"
        "vue" -> "Vue"
        "entretien" -> "Entretien"
        "acceptee" -> "Acceptée"
        "refusee" -> "Refusée"
        else -> "Retirée"
    }

    fun retirable(etat: String): Boolean = etat == "envoyee" || etat == "vue" || etat == "entretien"

    fun etatAvenant(etat: String): String = when (etat) {
        "demande" -> "Demandé"
        "a_signer" -> "À signer sur papier"
        "applique" -> "Appliqué"
        "refuse" -> "Refusé"
        else -> "Annulé"
    }
}

suspend fun ApiClient.offresStage(): List<OffreStage> = get("/stages/offres", ListSerializer(OffreStage.serializer()))

suspend fun ApiClient.candidaturesStage(): List<CandidatureStage> =
    get("/stages/candidatures", ListSerializer(CandidatureStage.serializer()))

suspend fun ApiClient.elevesSuivisStage(): List<EleveSuivi> =
    get("/stages/recherche/mes-eleves", ListSerializer(EleveSuivi.serializer()))

/** Les avenants d'un stage : sans le stage, la route est réservée à l'équipe. */
suspend fun ApiClient.avenantsStage(stageId: String): List<AvenantStage> =
    get("/stages/avenants?stage=${ApiClient.seg(stageId)}", ListSerializer(AvenantStage.serializer()))

suspend fun ApiClient.candidaterOffreStage(offreId: String, eleveId: String, message: String, cle: String? = null) {
    val corps = buildJsonObject {
        put("eleve_id", eleveId)
        if (message.isNotBlank()) put("message", message.trim())
    }.toString()
    post("/stages/offres/${ApiClient.seg(offreId)}/candidatures", corps, String.serializer(), cle = cle)
}

suspend fun ApiClient.retirerCandidatureStage(id: String) {
    postSansReponse("/stages/candidatures/${ApiClient.seg(id)}", """{"etat":"retiree"}""")
}

suspend fun ApiClient.demanderAvenantStage(stageId: String, motif: String, cle: String? = null) {
    val corps = buildJsonObject { put("motif", motif.trim()) }.toString()
    post("/stages/dossiers/${ApiClient.seg(stageId)}/avenants", corps, String.serializer(), cle = cle)
}
