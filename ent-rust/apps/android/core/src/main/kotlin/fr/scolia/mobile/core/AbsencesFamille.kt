package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Famille (12/AS2, AS3) : annoncer une absence et joindre une pièce ----------
// Le serveur décide de tout (lien parent, majorité, motif, période, doublon, type et taille de la pièce).

@Serializable
data class DeclarationFamilleBody(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("debut_jour") val debutJour: String,
    @SerialName("fin_jour") val finJour: String,
    val motif: String,
    val commentaire: String? = null,
)

@Serializable
data class EpisodeFamille(
    val id: String,
    @SerialName("jour_debut") val jourDebut: String,
    @SerialName("jour_fin") val jourFin: String,
    @SerialName("a_justifier") val aJustifier: Boolean = false,
    val libelle: String = "",
)

@Serializable
data class FichierPiece(
    val nom: String,
    @SerialName("mime_type") val mimeType: String,
    @SerialName("contenu_base64") val contenuBase64: String,
)

@Serializable
data class PieceBody(val fichier: FichierPiece)

@Serializable
data class JustificatifRecu(val id: String)

object AbsencesFamille {
    const val OCTETS_MAX = 8 * 1024 * 1024
    private val JOUR = Regex("""\d{4}-\d{2}-\d{2}""")

    /** Message d'erreur de la saisie ; `null` si elle peut partir. Dates `AAAA-MM-JJ`, dernier jour vide = un seul jour. */
    fun erreur(debutJour: String, finJour: String, motif: String, commentaire: String): String? {
        val d = debutJour.trim()
        val f = finJour.trim().ifEmpty { d }
        return when {
            motif.isBlank() -> "Choisissez un motif."
            !JOUR.matches(d) || !JOUR.matches(f) -> "Date invalide (AAAA-MM-JJ)."
            f < d -> "Le dernier jour ne peut pas précéder le premier."
            commentaire.length > AppelParent.COMMENTAIRE_MAX -> "Le commentaire est limité à ${AppelParent.COMMENTAIRE_MAX} caractères."
            else -> null
        }
    }

    fun corps(eleveId: String, debutJour: String, finJour: String, motif: String, commentaire: String): DeclarationFamilleBody? {
        if (erreur(debutJour, finJour, motif, commentaire) != null) return null
        val d = debutJour.trim()
        return DeclarationFamilleBody(eleveId, d, finJour.trim().ifEmpty { d }, motif, commentaire.trim().ifEmpty { null })
    }

    fun intention(b: DeclarationFamilleBody): String = "absence-famille:${b.eleveId}:${b.debutJour}:${b.finJour}:${b.motif}"

    /** Épisodes auxquels une pièce peut encore être jointe. */
    fun aCompleter(l: List<EpisodeFamille>) = l.filter { it.aJustifier }
}

suspend fun ApiClient.declarerAbsenceFamille(corps: DeclarationFamilleBody, cle: String? = null): DeclarationEnregistree =
    post("/vs/declarations/famille", json.encodeToString(DeclarationFamilleBody.serializer(), corps), DeclarationEnregistree.serializer(), cle = cle)

suspend fun ApiClient.episodesFamille(eleveId: String): List<EpisodeFamille> =
    get("/assiduite/eleves/${ApiClient.seg(eleveId)}/episodes", ListSerializer(EpisodeFamille.serializer()))

suspend fun ApiClient.joindrePiece(episodeId: String, fichier: FichierPiece, cle: String? = null): JustificatifRecu =
    post("/assiduite/episodes/${ApiClient.seg(episodeId)}/justificatifs", json.encodeToString(PieceBody.serializer(), PieceBody(fichier)), JustificatifRecu.serializer(), cle = cle)
