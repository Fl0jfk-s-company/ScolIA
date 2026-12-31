package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.nullable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// ---------- Compléments de la messagerie (socle 16) : charte, mot de la famille, écriture discrète, flux, documents ----------
// Mêmes routes que le web (`ent-web-api/src/messagerie_complements.rs`). Le serveur décide des droits.

@Serializable
data class CharteMessagerie(val version: Int, val texte: String, val acceptee: Boolean)

/** Envoi limité par la direction : message neutre et demande de réexamen (MSG-335). */
@Serializable
data class MaRestriction(
    val information: String,
    @SerialName("demande_en_attente") val demandeEnAttente: Boolean,
    @SerialName("peut_demander") val peutDemander: Boolean,
    @SerialName("derniere_reponse") val derniereReponse: String? = null,
)

suspend fun ApiClient.maRestriction(): MaRestriction? =
    get("/messagerie/protection/ma-restriction", MaRestriction.serializer().nullable)

suspend fun ApiClient.demanderReexamen(message: String, cle: String? = null) =
    postSansReponse("/messagerie/protection/ma-restriction/reexamen", buildJsonObject { put("message", message) }.toString(), cle)

@Serializable
data class BoiteDiscrete(
    @SerialName("boite_id") val boiteId: String,
    val libelle: String,
    @SerialName("message_accueil") val messageAccueil: String? = null,
    @SerialName("bandeau_urgence") val bandeauUrgence: String = "",
)

@Serializable
data class FluxFil(@SerialName("fil_id") val filId: String)

@Serializable
data class FluxMessages(
    val curseur: String,
    val tronque: Boolean = false,
    val resynchro: Boolean = false,
    val fils: List<FluxFil> = emptyList(),
)

@Serializable
data class CarteDocument(
    val id: String,
    @SerialName("message_id") val messageId: String,
    val lisible: Boolean = false,
    val titre: String? = null,
)

object MessagerieComplements {
    /** Attente demandée au serveur : sous le délai de lecture du transport (15 s). */
    const val ATTENTE_FLUX_S = 10

    /** Pause entre deux relevés, et après un échec. */
    const val PAUSE_FLUX_MS = 2_000L
    const val PAUSE_ECHEC_MS = 20_000L

    val OBJETS_MOT = listOf(
        "retard" to "Retard",
        "absence" to "Absence",
        "demande" to "Demande",
        "information" to "Information",
    )

    fun chemineFlux(curseur: String?): String =
        "/messages/flux?attente=$ATTENTE_FLUX_S" + (curseur?.let { "&apres=${ApiClient.seg(it)}" } ?: "")

    /** Faut-il relire l'écran ? `filOuvert` nul : la liste. */
    fun aRelire(flux: FluxMessages, filOuvert: String?): Boolean =
        flux.resynchro || (if (filOuvert == null) flux.fils.isNotEmpty() else flux.fils.any { it.filId == filOuvert })

    /** Type d'un document d'après ses premiers octets (la carte ne le donne pas). */
    fun typeDocument(o: ByteArray): String {
        fun debute(vararg v: Int) = o.size >= v.size && v.indices.all { o[it] == v[it].toByte() }
        return when {
            debute(0x25, 0x50, 0x44, 0x46) -> "application/pdf"
            debute(0x89, 0x50, 0x4E, 0x47) -> "image/png"
            debute(0xFF, 0xD8, 0xFF) -> "image/jpeg"
            else -> "application/octet-stream"
        }
    }
}

suspend fun ApiClient.charteMessagerie(): CharteMessagerie =
    get("/messagerie/charte", CharteMessagerie.serializer())

suspend fun ApiClient.accepterCharteMessagerie(version: Int, cle: String? = null) =
    postSansReponse("/messagerie/charte/accepter", buildJsonObject { put("version", version) }.toString(), cle)

/** Mot de la famille à l'établissement (MSG-121). */
suspend fun ApiClient.ecrireMotFamille(eleveId: String, objet: String, corps: String, cle: String? = null): JsonElement =
    post(
        "/messages/mots/famille",
        buildJsonObject { put("eleve_id", eleveId); put("objet", objet); put("corps", corps) }.toString(),
        JsonElement.serializer(),
        cle = cle,
    )

suspend fun ApiClient.boitesDiscretes(): List<BoiteDiscrete> =
    get("/messagerie/discret/boites", ListSerializer(BoiteDiscrete.serializer()))

/** Écriture discrète d'un élève (MSG-128) : ses responsables ne la voient pas. */
suspend fun ApiClient.ecrireDiscretement(boiteId: String, message: String, cle: String? = null): JsonElement =
    post(
        "/messagerie/discret",
        buildJsonObject { put("boite_id", boiteId); put("message", message) }.toString(),
        JsonElement.serializer(),
        cle = cle,
    )

suspend fun ApiClient.fluxMessages(curseur: String?): FluxMessages =
    get(MessagerieComplements.chemineFlux(curseur), FluxMessages.serializer())

suspend fun ApiClient.cartesDocument(filId: String): List<CarteDocument> =
    get("/messages/fils/${ApiClient.seg(filId)}/cartes", ListSerializer(CarteDocument.serializer()))

suspend fun ApiClient.octetsCarteDocument(carteId: String): ByteArray =
    getOctets("/messages/cartes/${ApiClient.seg(carteId)}/document")
