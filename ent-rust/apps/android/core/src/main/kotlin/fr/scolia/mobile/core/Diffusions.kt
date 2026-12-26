package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// « Messages de l'établissement » (socle 8, lot N9 ; diffusions) : chacun, quel que soit son rôle, lit les messages que la direction, la
// vie scolaire ou un responsable lui a diffusés, et les marque lus (la relance des non-lecteurs s'appuie dessus). Composer, valider à
// quatre yeux, annuler, suivre et relancer restent sur le web (tâche de bureau). Sources : `ent-api/src/ntf_routes.rs`,
// `ent-db/src/ntf/diffusion_db.rs`. Tant qu'aucun fournisseur n'est branché, la remise est simulée : le message se lit ici, sans push ni SMS.

/** `GET /notifications/diffusions/recues` : un message que **j'ai reçu**. */
@Serializable
data class DiffusionRecue(
    @SerialName("diffusion_id") val diffusionId: String,
    val titre: String,
    val texte: String,
    @SerialName("recue_le") val recueLe: String? = null,
    @SerialName("lu_le") val luLe: String? = null,
)

object CheminsDiffusions {
    const val RECUES = "/notifications/diffusions/recues"
    fun lire(id: String) = "/notifications/diffusions/${ApiClient.seg(id)}/lire"
}

suspend fun ApiClient.diffusionsRecues(): List<DiffusionRecue> =
    get(CheminsDiffusions.RECUES, ListSerializer(DiffusionRecue.serializer()))

/** Marquer lu : geste explicite (ouverture du message), rejouable sans effet. 404 : message qui n'est pas à moi. */
suspend fun ApiClient.lireDiffusion(id: String, cle: String? = null) {
    postSansReponse(CheminsDiffusions.lire(id), "{}", cle)
}

/** Logique d'écran pure (testée hors Android). */
object Diffusions {
    /** Non lus d'abord, puis le plus récent. */
    fun trier(l: List<DiffusionRecue>): List<DiffusionRecue> =
        l.sortedWith(compareByDescending<DiffusionRecue> { it.luLe == null }.thenByDescending { it.recueLe ?: "" })

    fun nonLus(l: List<DiffusionRecue>): Int = l.count { it.luLe == null }

    fun titreSection(l: List<DiffusionRecue>): String {
        val n = nonLus(l)
        return when (n) {
            0 -> "Messages de l'établissement"
            1 -> "Messages de l'établissement (1 non lu)"
            else -> "Messages de l'établissement ($n non lus)"
        }
    }

    fun intentionLire(id: String) = "diffusion-lire-$id"
}
