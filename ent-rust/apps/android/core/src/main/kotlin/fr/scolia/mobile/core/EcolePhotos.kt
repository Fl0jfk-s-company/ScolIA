package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// Premier degré (socle 50) : photos de classe sous droit à l'image et mot aux familles. Sources : `ent-types/src/ecole.rs`,
// `ent-db/src/ecole_l35.rs`. Le serveur décide de tout : qui publie, quels élèves peuvent apparaître, qui voit.

@Serializable
data class ElevePhotoClasse(
    @SerialName("eleve_id") val eleveId: String,
    val prenom: String,
    val nom: String,
    val autorise: Boolean = false,
)

@Serializable
data class PhotoClasse(
    val id: String,
    @SerialName("classe_id") val classeId: String,
    val legende: String = "",
    @SerialName("publiee_le") val publieeLe: String,
    @SerialName("visible_familles") val visibleFamilles: Boolean = true,
)

@Serializable
data class PhotoClasseSaisie(
    val legende: String,
    @SerialName("mime_type") val mimeType: String,
    @SerialName("contenu_base64") val contenuBase64: String,
    val eleves: List<String>,
    val attestation: Boolean,
)

@Serializable
data class MotClasseBody(
    @SerialName("eleve_ids") val eleveIds: List<String>,
    val type: String,
    val corps: String,
)

@Serializable
data class MotClasseBilan(val ecrits: List<String> = emptyList(), @SerialName("non_ecrits") val nonEcrits: List<String> = emptyList())

object EcolePhotos {
    const val LEGENDE_MAX = 200

    /** Première chose à corriger avant de publier (`null` : prêt). */
    fun erreur(image: Boolean, legende: String, attestation: Boolean): String? = when {
        !image -> "Choisissez une photo."
        legende.trim().length > LEGENDE_MAX -> "La légende dépasse $LEGENDE_MAX caractères."
        !attestation -> "Confirmez qu'aucun autre enfant n'est reconnaissable."
        else -> null
    }

    fun phraseBilan(b: MotClasseBilan): String {
        val parti = when (val n = b.ecrits.size) {
            0 -> "Aucun mot n'a été écrit."
            1 -> "Le mot est écrit pour 1 élève."
            else -> "Le mot est écrit pour $n élèves."
        }
        return if (b.nonEcrits.isEmpty()) parti else "$parti Il n'a pas pu l'être pour ${b.nonEcrits.size} élève(s)."
    }
}

suspend fun ApiClient.elevesPhotoClasse(classeId: String): List<ElevePhotoClasse> =
    get("/ecoles/classes/${ApiClient.seg(classeId)}/photos/eleves", ListSerializer(ElevePhotoClasse.serializer()))

suspend fun ApiClient.photosClasse(classeId: String): List<PhotoClasse> =
    get("/ecoles/classes/${ApiClient.seg(classeId)}/photos", ListSerializer(PhotoClasse.serializer()))

suspend fun ApiClient.publierPhotoClasse(classeId: String, saisie: PhotoClasseSaisie, cle: String? = null): PhotoClasse =
    post(
        "/ecoles/classes/${ApiClient.seg(classeId)}/photos",
        json.encodeToString(PhotoClasseSaisie.serializer(), saisie),
        PhotoClasse.serializer(),
        cle = cle,
    )

suspend fun ApiClient.photosClasseFamille(eleveId: String): List<PhotoClasse> =
    get("/ecoles/famille/photos/${ApiClient.seg(eleveId)}", ListSerializer(PhotoClasse.serializer()))

/** Image d'une photo ; `eleveId` pour la lecture par sa famille. */
suspend fun ApiClient.imagePhotoClasse(photoId: String, eleveId: String? = null): ByteArray =
    getOctets("/ecoles/photos/${ApiClient.seg(photoId)}/contenu" + (eleveId?.let { "?eleve=${ApiClient.q(it)}" } ?: ""))

suspend fun ApiClient.retirerPhotoClasse(photoId: String, cle: String? = null) {
    envoyerSansReponse("POST", "/ecoles/photos/${ApiClient.seg(photoId)}/retirer", "{}", cle)
}

suspend fun ApiClient.motAuxFamilles(eleveIds: List<String>, corps: String, cle: String? = null): MotClasseBilan =
    post(
        "/messages/mots/classe",
        json.encodeToString(MotClasseBody.serializer(), MotClasseBody(eleveIds, "information", corps.trim())),
        MotClasseBilan.serializer(),
        cle = cle,
    )
