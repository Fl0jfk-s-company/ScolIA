package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.util.Base64

// ---------- Pièces demandées à la famille, hors inscriptions (socle 7, lot D5) ----------
// Sources : `ent-types/src/documents_pieces.rs` et `ent-api/src/documents_pieces.rs`
// (`GET /documents/pieces/mes-demandes`, `POST /documents/pieces/demandes/{id}/depot`). Le serveur relit le droit à chaque
// appel ; la pièce déposée reste en quarantaine jusqu'à l'analyse antivirus, puis l'établissement la contrôle.

@Serializable
data class PieceDossier(
    @SerialName("demande_id") val demandeId: String,
    val libelle: String,
    val obligatoire: Boolean = false,
    val echeance: String? = null,
    val motif: String = "",
    /** `a_fournir`, `en_analyse`, `a_controler`, `refusee`, `perimee`. */
    val etat: String,
    @SerialName("refus_motif") val refusMotif: String? = null,
    val conseil: String = "",
)

/** `prenom` vide : les pièces de la personne connectée elle-même. */
@Serializable
data class PiecesDossierSujet(val prenom: String = "", val lignes: List<PieceDossier> = emptyList())

@Serializable
data class DepotPieceDossierBody(val fichiers: List<String>)

object PiecesDossier {
    const val PHOTOS_MAX = 50
    const val OCTETS_MAX = 45 * 1024 * 1024

    /** On ne dépose que ce qui est attendu : ni en cours d'analyse, ni déjà en attente de contrôle. */
    fun aDeposer(p: PieceDossier): Boolean = p.etat == "a_fournir" || p.etat == "refusee" || p.etat == "perimee"

    fun etat(p: PieceDossier): String = when (p.etat) {
        "a_fournir" -> "À fournir"
        "en_analyse" -> "Reçue, analyse en cours"
        "a_controler" -> "Reçue, en attente de vérification"
        "refusee" -> "Refusée" + (p.refusMotif?.takeIf { it.isNotBlank() }?.let { " : $it" } ?: "")
        "perimee" -> "Périmée"
        else -> "En cours"
    }

    /** `2026-09-15` devient « Pour le 15/09/2026 » ; une date illisible n'est pas affichée. */
    fun echeance(p: PieceDossier): String? = p.echeance?.split("-")?.takeIf { it.size == 3 }?.let { "Pour le ${it[2]}/${it[1]}/${it[0]}" }

    /** `null` si rien à envoyer, trop de photos ou trop lourd. */
    fun corps(photos: List<ByteArray>): DepotPieceDossierBody? {
        if (photos.isEmpty() || photos.size > PHOTOS_MAX) return null
        if (photos.any { it.isEmpty() } || photos.sumOf { it.size.toLong() } > OCTETS_MAX) return null
        return DepotPieceDossierBody(photos.map { Base64.getEncoder().encodeToString(it) })
    }

    /** Un même envoi repris après une coupure garde la même clé d'idempotence. */
    fun intention(demandeId: String, corps: DepotPieceDossierBody): String = "piece-demandee:$demandeId:${corps.fichiers.hashCode()}"

    const val MESSAGE_DEPOSEE = "Pièce envoyée. L'établissement la vérifiera."
}

suspend fun ApiClient.mesPiecesDossier(): List<PiecesDossierSujet> =
    get("/documents/pieces/mes-demandes", ListSerializer(PiecesDossierSujet.serializer()))

suspend fun ApiClient.deposerPieceDossier(demandeId: String, corps: DepotPieceDossierBody, cle: String? = null) {
    postSansReponse("/documents/pieces/demandes/${ApiClient.seg(demandeId)}/depot", json.encodeToString(DepotPieceDossierBody.serializer(), corps), cle)
}
