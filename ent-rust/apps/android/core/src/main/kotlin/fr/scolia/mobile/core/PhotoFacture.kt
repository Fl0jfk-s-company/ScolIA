package fr.scolia.mobile.core

import java.security.MessageDigest
import java.util.Base64
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Photo de facture (socle 48, lot CG20 ; fiche CG-M1, tranche « dépôt ») ----------
// Sources : `ent-types/src/comptabilite_pieces.rs` (`DeposerPieceBody`, `PieceEntranteDto`) et `ent-api/src/comptabilite_pieces.rs`.
// Le mobile ne fait que déposer : la lecture, la validation à deux couches et la comptabilisation restent sur le web. Le serveur
// décide de tout (droit `factures_fournisseurs.deposer`, type réel du fichier, antivirus, doublon par empreinte). La photo est
// réduite et réencodée sur l'appareil (donc sans métadonnées de position), jamais gardée hors ligne.

@Serializable
data class DeposerPieceMobileBody(
    val nom: String,
    @SerialName("contenu_base64") val contenuBase64: String,
    val canal: String = "mobile",
    @SerialName("type_piece") val typePiece: String = "facture",
)

@Serializable
data class PieceDeposee(
    val id: String,
    val numero: String,
    /** `quarantaine`, `a_lire`, `a_valider`, `validee`, `classee`, `rejetee`. */
    val etat: String,
    @SerialName("quarantaine_motif") val quarantaineMotif: String? = null,
    val alertes: Int = 0,
)

/** Logique d'écran pure (testée hors Android). */
object PhotoFacture {
    const val PREFIXE_CHEMINS = "/comptabilite/pieces"

    /** Plus grand côté d'une photo envoyée, et taille maximale acceptée par l'appli (le serveur a sa propre limite). */
    const val COTE_MAX = 2500
    const val OCTETS_MAX = 8 * 1024 * 1024

    val MODULE = Module("PHOTO_FACTURE", "Photo de facture", 158, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.a("factures_fournisseurs.deposer") || c.a("factures_fournisseurs.gerer"))
    }

    /** Les seuls types que le serveur accepte ; un ticket de note de frais passe par le module « Notes de frais » (R-CG54). */
    val TYPES: List<Pair<String, String>> = listOf("facture" to "Facture", "releve" to "Relevé", "autre" to "Autre pièce")

    /** Facteur entier de sous-échantillonnage pour que le plus grand côté ne dépasse pas le double de [COTE_MAX]. */
    fun echantillon(largeur: Int, hauteur: Int): Int {
        var n = 1
        while (maxOf(largeur, hauteur) / n > COTE_MAX * 2) n *= 2
        return n
    }

    fun nom(horodatage: String): String = "photo-$horodatage.jpg"

    /** `null` si la photo est vide ou trop lourde : rien n'est envoyé. */
    fun corps(nom: String, octets: ByteArray, typePiece: String): DeposerPieceMobileBody? {
        if (octets.isEmpty() || octets.size > OCTETS_MAX || TYPES.none { it.first == typePiece }) return null
        return DeposerPieceMobileBody(nom, Base64.getEncoder().encodeToString(octets), typePiece = typePiece)
    }

    /** Une même photo renvoyée après une coupure garde la même intention, donc la même clé d'idempotence. */
    fun intention(corps: DeposerPieceMobileBody): String {
        val h = MessageDigest.getInstance("SHA-256").digest(corps.contenuBase64.toByteArray())
        return "piece:${corps.typePiece}:" + h.joinToString("") { "%02x".format(it) }
    }

    fun message(p: PieceDeposee): String =
        if (p.etat == "quarantaine") {
            "Fichier mis en quarantaine (${p.numero}) : il ne sera pas lu."
        } else {
            "Pièce ${p.numero} déposée. La lecture et la validation se font sur le web."
        }
}

suspend fun ApiClient.deposerPieceFacture(corps: DeposerPieceMobileBody, cle: String? = null): PieceDeposee =
    post(
        "/comptabilite/pieces",
        json.encodeToString(DeposerPieceMobileBody.serializer(), corps),
        PieceDeposee.serializer(),
        cle = cle,
    )
