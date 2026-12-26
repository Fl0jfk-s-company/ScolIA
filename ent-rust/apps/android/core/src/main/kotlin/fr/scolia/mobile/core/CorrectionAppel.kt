package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Appel : minutes de retard et correction après validation (mêmes routes que le web) ----------
// Sources : `ent-api/src/assiduite.rs` (`/appels/{id}/v2*`), `ent-types/src/assiduite.rs`. Les droits et délais sont ceux du
// serveur : un intervenant corrige le jour même, la vie scolaire ensuite, chaque correction avec un motif et historisée.

/** Ligne lue avec sa version : une correction part de ce que la personne a sous les yeux. */
@Serializable
data class LigneAppelDetail(
    @SerialName("eleve_id") val eleveId: String,
    val etat: String,
    @SerialName("minutes_retard") val minutesRetard: Int? = null,
    val version: Int,
)

@Serializable
data class AppelDetail(val lignes: List<LigneAppelDetail> = emptyList())

@Serializable
data class PointerRetardBody(@SerialName("eleve_id") val eleveId: String, val etat: String = "retard", val minutes: Int)

@Serializable
data class CorrectionLigneBody(
    @SerialName("eleve_id") val eleveId: String,
    val etat: String,
    val minutes: Int? = null,
    @SerialName("motif_code") val motifCode: String,
    @SerialName("motif_texte") val motifTexte: String? = null,
    @SerialName("version_base") val versionBase: Int,
)

object CorrectionAppel {
    /** Motifs proposés au professeur, dans l'ordre du web. */
    val MOTIFS = listOf(
        "erreur_saisie" to "Erreur de saisie",
        "billet_entree" to "Billet d'entrée à la vie scolaire",
        "oubli" to "Oubli",
    )

    const val LIGNE_CHANGEE = "Cette ligne a été corrigée par quelqu'un d'autre. Vérifiez, puis recommencez si besoin."

    /** Minutes de retard : entier de 1 à 600, sinon `null`. */
    fun minutes(texte: String): Int? = texte.trim().toIntOrNull()?.takeIf { it in 1..600 }
}

suspend fun ApiClient.appelDetail(appelId: String): AppelDetail =
    get("/appels/${ApiClient.seg(appelId)}/v2", AppelDetail.serializer())

suspend fun ApiClient.pointerRetard(appelId: String, eleveId: String, minutes: Int, cle: String? = null): LigneAppelDetail =
    post(
        "/appels/${ApiClient.seg(appelId)}/v2/lignes",
        json.encodeToString(PointerRetardBody.serializer(), PointerRetardBody(eleveId, minutes = minutes)),
        LigneAppelDetail.serializer(),
        cle = cle,
    )

suspend fun ApiClient.corrigerLigne(appelId: String, corps: CorrectionLigneBody, cle: String? = null): LigneAppelDetail =
    post(
        "/appels/${ApiClient.seg(appelId)}/v2/corrections",
        json.encodeToString(CorrectionLigneBody.serializer(), corps),
        LigneAppelDetail.serializer(),
        cle = cle,
    )
