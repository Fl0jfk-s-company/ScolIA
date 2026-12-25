package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// ---------- Messagerie entre collègues (socle 16, MSG-134 ; R-M46). Personnel seulement. ----------
// Sources : `ent-api/src/messagerie_collegues.rs` (préfixe `/messagerie/collegues`) et `ent-db/src/msg_col.rs`.
// Tables distinctes des fils avec les familles : élèves et familles n'y ont aucun chemin. Le serveur juge chaque geste.
// Aucune donnée gardée hors ligne. Miroir : `Collegues.swift`.

@Serializable
data class ColCollegue(
    @SerialName("user_id") val userId: String,
    val nom: String,
    val role: String = "",
)

/** `nature` : `direct` ou `salon` ; `visibilite` : `tous`, `prive` ou `role` ; `avis` : `tout` ou `rien`. */
@Serializable
data class ColConversation(
    val id: String,
    val nature: String,
    val nom: String,
    val description: String = "",
    val visibilite: String = "prive",
    @SerialName("role_reserve") val roleReserve: String? = null,
    val general: Boolean = false,
    @SerialName("dernier_message_le") val dernierMessageLe: String = "",
    @SerialName("dernier_extrait") val dernierExtrait: String? = null,
    @SerialName("non_lus") val nonLus: Long = 0,
    val avis: String = "rien",
    val membre: Boolean = false,
    val gerant: Boolean = false,
)

@Serializable
data class ColMembre(
    @SerialName("user_id") val userId: String,
    val nom: String,
    val role: String = "",
    val gerant: Boolean = false,
    @SerialName("lu_le") val luLe: String = "",
)

@Serializable
data class ColDetail(
    val conversation: ColConversation,
    val membres: List<ColMembre> = emptyList(),
    @SerialName("peut_gerer") val peutGerer: Boolean = false,
)

/** `etat` : `en_quarantaine` (analyse en cours), `saine`, `infectee` ou `rejetee`. */
@Serializable
data class ColPiece(
    val id: String,
    @SerialName("message_id") val messageId: String,
    val nom: String,
    val mime: String = "",
    val taille: Long = 0,
    val etat: String = "en_quarantaine",
)

@Serializable
data class ColMessage(
    val id: String,
    @SerialName("auteur_user_id") val auteurUserId: String,
    @SerialName("auteur_nom") val auteurNom: String,
    val corps: String = "",
    @SerialName("reponse_a") val reponseA: String? = null,
    @SerialName("cree_le") val creeLe: String,
    @SerialName("modifie_le") val modifieLe: String? = null,
    val retire: Boolean = false,
    @SerialName("de_moi") val deMoi: Boolean = false,
    val pieces: List<ColPiece> = emptyList(),
)

@Serializable
data class ColDirecteBody(@SerialName("user_id") val userId: String)

@Serializable
data class ColSalonBody(
    val nom: String,
    val description: String,
    val visibilite: String,
    @SerialName("role_reserve") val roleReserve: String? = null,
    val membres: List<String> = emptyList(),
)

/** `id` : choisi par l'appli, pour réessayer sans doublon. */
@Serializable
data class ColNouveauMessage(
    val id: String,
    val corps: String,
    @SerialName("reponse_a") val reponseA: String? = null,
    @SerialName("avec_pieces") val avecPieces: Boolean = false,
)

@Serializable
data class ColCree(val id: String)

@Serializable
data class ColLuBody(@SerialName("message_id") val messageId: String)

@Serializable
data class ColAvisBody(val avis: String)

@Serializable
data class ColCorrectionBody(val corps: String)

@Serializable
data class ColPieceBody(
    val nom: String,
    val mime: String,
    @SerialName("contenu_base64") val contenuBase64: String,
) {
    override fun toString() = "ColPieceBody(<masqué>)"
}

object Collegues {
    val MODULE = Module("COLLEGUES", "Collègues", 95, "message")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL }

    const val CORPS_MAX = 8_000
    const val NOM_SALON_MAX = 80
    const val DESCRIPTION_MAX = 500
    const val PIECE_MAX_OCTETS = 20 * 1024 * 1024
    const val PAGE = 50

    /** Intervalle de rafraîchissement d'un fil ouvert au premier plan. */
    const val RAFRAICHIR_MS = 10_000L

    const val MESSAGE_COUPURE = "La connexion a échoué : le message n'est peut-être pas parti. Renvoyez-le sans le modifier : il ne sera pas envoyé deux fois."
    const val PIECE_TROP_LOURDE = "Fichier trop lourd : 20 Mo au plus."
    const val PIECE_ILLISIBLE = "Ce fichier n'a pas pu être lu."
    const val PIECE_NON_AFFICHABLE = "Ce format ne s'ouvre pas dans l'application : consultez-le sur le site."

    /** Formats admis par le serveur, proposés au sélecteur de documents. */
    val TYPES_DOCUMENTS = listOf(
        "application/pdf", "image/png", "image/jpeg", "image/gif", "image/webp", "text/plain",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "application/vnd.oasis.opendocument.text",
        "application/vnd.oasis.opendocument.spreadsheet",
        "application/vnd.oasis.opendocument.presentation",
    )

    /** Rôles du personnel réservables par un salon de rôle : l'appli ne propose que le sien. */
    fun libelleVisibilite(v: String): String = when (v) {
        "tous" -> "Ouvert à tout le personnel"
        "role" -> "Réservé à mon rôle"
        else -> "Privé (membres choisis)"
    }

    fun erreurMessage(saisie: String, avecPiece: Boolean): String? {
        val t = saisie.trim()
        return when {
            t.isEmpty() && !avecPiece -> "Écrivez votre message."
            t.codePointCount(0, t.length) > CORPS_MAX -> "Message de $CORPS_MAX caractères au plus."
            else -> null
        }
    }

    fun erreurSalon(nom: String, description: String): String? {
        val n = nom.trim()
        val d = description.trim()
        return when {
            n.isEmpty() -> "Donnez un nom au salon."
            n.codePointCount(0, n.length) > NOM_SALON_MAX -> "Nom de $NOM_SALON_MAX caractères au plus."
            d.codePointCount(0, d.length) > DESCRIPTION_MAX -> "Description de $DESCRIPTION_MAX caractères au plus."
            else -> null
        }
    }

    fun corpsSalon(nom: String, description: String, visibilite: String, monRole: String, membres: Collection<String>) =
        ColSalonBody(
            nom.trim(), description.trim(), visibilite,
            roleReserve = if (visibilite == "role") monRole else null,
            membres = membres.sorted(),
        )

    /** Même texte, même réponse, même pièce : même clé (et même identifiant de message) tant que l'issue est incertaine. */
    fun intentionEnvoi(conversation: String, corps: String, reponseA: String?, piece: String?) =
        "collegues-envoi:$conversation:${reponseA.orEmpty()}\u001F${piece.orEmpty()}\u001F${corps.trim()}"

    fun libelleEtatPiece(etat: String): String? = when (etat) {
        "saine" -> null
        "en_quarantaine" -> "En cours d'analyse"
        "infectee" -> "Refusé par l'antivirus"
        else -> "Fichier refusé"
    }

    fun libelleTaille(octets: Long): String = when {
        octets >= 1024 * 1024 -> "%.1f Mo".format(java.util.Locale.FRANCE, octets / (1024.0 * 1024.0))
        else -> "${maxOf(1, octets / 1024)} Ko"
    }

    fun detailConversation(c: ColConversation): String = listOfNotNull(
        c.dernierExtrait,
        if (c.nature == "salon") "Salon" else null,
    ).joinToString(" · ")

    fun libelleNonLus(n: Long): String? = if (n <= 0) null else if (n == 1L) "1 non lu" else "$n non lus"

    /** `2026-12-24T09:05:00.123456Z` → `24/12 10:05` (heure locale) ; illisible : rendu tel quel. */
    fun quand(iso: String, zone: ZoneId = ZoneId.systemDefault()): String = try {
        OffsetDateTime.parse(iso).atZoneSameInstant(zone).format(DateTimeFormatter.ofPattern("dd/MM HH:mm"))
    } catch (e: java.time.format.DateTimeParseException) {
        iso
    }

    fun citation(m: ColMessage): String = when {
        m.retire -> "Message retiré"
        m.corps.isBlank() -> "Pièce jointe"
        else -> m.corps.take(80)
    }

    /**
     * Fusionne la dernière page relue (`recents`, du plus ancien au plus récent) avec l'historique affiché : les messages
     * relus remplacent les leurs (correction, retrait, état des pièces). Une page pleine sans aucun message commun veut
     * dire qu'il y a un trou : on repart de la page relue.
     */
    fun fusionner(affiches: List<ColMessage>, recents: List<ColMessage>, page: Int = PAGE): List<ColMessage> {
        if (recents.isEmpty()) return recents
        val ids = recents.map { it.id }.toSet()
        if (affiches.none { it.id in ids } && recents.size >= page) return recents
        return affiches.filter { it.id !in ids } + recents
    }
}

private const val COL = "/messagerie/collegues"

suspend fun ApiClient.colAnnuaire(recherche: String = ""): List<ColCollegue> {
    val q = recherche.trim()
    return get("$COL/annuaire" + if (q.isEmpty()) "" else "?q=${ApiClient.q(q)}", ListSerializer(ColCollegue.serializer()))
}

suspend fun ApiClient.colConversations(): List<ColConversation> =
    get("$COL/conversations", ListSerializer(ColConversation.serializer()))

suspend fun ApiClient.colOuvrirDirecte(userId: String, cle: String? = null): ColConversation =
    post("$COL/directes", json.encodeToString(ColDirecteBody.serializer(), ColDirecteBody(userId)), ColConversation.serializer(), cle = cle)

suspend fun ApiClient.colCreerSalon(corps: ColSalonBody, cle: String? = null): ColConversation =
    post("$COL/salons", json.encodeToString(ColSalonBody.serializer(), corps), ColConversation.serializer(), cle = cle)

suspend fun ApiClient.colDetail(id: String): ColDetail =
    get("$COL/conversations/${ApiClient.seg(id)}", ColDetail.serializer())

suspend fun ApiClient.colMessages(id: String, avant: String? = null, limite: Int = Collegues.PAGE): List<ColMessage> =
    get(
        "$COL/conversations/${ApiClient.seg(id)}/messages?limite=$limite" + (avant?.let { "&avant=${ApiClient.q(it)}" } ?: ""),
        ListSerializer(ColMessage.serializer()),
    )

suspend fun ApiClient.colEcrire(conversation: String, corps: ColNouveauMessage, cle: String? = null): ColCree =
    post("$COL/conversations/${ApiClient.seg(conversation)}/messages", json.encodeToString(ColNouveauMessage.serializer(), corps), ColCree.serializer(), cle = cle)

suspend fun ApiClient.colMarquerLu(conversation: String, messageId: String) =
    postSansReponse("$COL/conversations/${ApiClient.seg(conversation)}/lu", json.encodeToString(ColLuBody.serializer(), ColLuBody(messageId)))

suspend fun ApiClient.colReglerAvis(conversation: String, avis: String) =
    envoyerSansReponse("PUT", "$COL/conversations/${ApiClient.seg(conversation)}/avis", json.encodeToString(ColAvisBody.serializer(), ColAvisBody(avis)))

/** Quitter un salon : retirer son propre identifiant. */
suspend fun ApiClient.colRetirerMembre(conversation: String, userId: String) =
    envoyerSansReponse("DELETE", "$COL/conversations/${ApiClient.seg(conversation)}/membres/${ApiClient.seg(userId)}", null)

suspend fun ApiClient.colCorriger(messageId: String, corps: String) =
    envoyerSansReponse("PUT", "$COL/messages/${ApiClient.seg(messageId)}", json.encodeToString(ColCorrectionBody.serializer(), ColCorrectionBody(corps.trim())))

suspend fun ApiClient.colRetirer(messageId: String) =
    envoyerSansReponse("DELETE", "$COL/messages/${ApiClient.seg(messageId)}", null)

suspend fun ApiClient.colJoindre(messageId: String, piece: ColPieceBody, cle: String? = null): ColPiece =
    post("$COL/messages/${ApiClient.seg(messageId)}/pieces", json.encodeToString(ColPieceBody.serializer(), piece), ColPiece.serializer(), cle = cle)

/** Octets en mémoire ; 409 tant que la pièce n'est pas `saine`. */
suspend fun ApiClient.colTelecharger(pieceId: String): ByteArray =
    getOctets("$COL/pieces/${ApiClient.seg(pieceId)}")
