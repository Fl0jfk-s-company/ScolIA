package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Fils de classe et de délégués animés (socle 16, MSG-233, MSG-126 ; R-M43). Élèves et personnel. ----------
// Sources : `ent-api/src/messagerie_classes.rs` (préfixe `/messagerie/classes`) et `ent-db/src/msg_groupes.rs`.
// Les familles n'y ont aucun accès. Le serveur juge chaque geste ; rien n'est gardé hors ligne. Miroir : `FilsClasse.swift`.

/** `nature` : `classe` ou `delegues`. */
@Serializable
data class FcFil(
    val id: String,
    val classe: String,
    val nature: String,
    val titre: String,
    val animateur: String = "",
    @SerialName("dernier_message_le") val dernierMessageLe: String = "",
    val extrait: String? = null,
    @SerialName("non_lus") val nonLus: Long = 0,
    val clos: Boolean = false,
    val muet: Boolean = false,
    val quitte: Boolean = false,
    @SerialName("reponses_ouvertes") val reponsesOuvertes: Boolean = true,
    val signalements: Long = 0,
)

@Serializable
data class FcParticipant(val nom: String, val eleve: Boolean = false, val animateur: Boolean = false)

@Serializable
data class FcDetail(
    val fil: FcFil,
    val participants: List<FcParticipant> = emptyList(),
    @SerialName("peut_ecrire") val peutEcrire: Boolean = false,
    @SerialName("raison_lecture_seule") val raisonLectureSeule: String? = null,
    @SerialName("peut_moderer") val peutModerer: Boolean = false,
    @SerialName("peut_quitter") val peutQuitter: Boolean = false,
    val mention: String = "",
)

@Serializable
data class FcMessage(
    val id: String,
    val auteur: String,
    @SerialName("auteur_eleve") val auteurEleve: Boolean = false,
    @SerialName("de_moi") val deMoi: Boolean = false,
    /** Vide si le message a été retiré ; un adulte garde le texte d'un message signalé. */
    val corps: String = "",
    @SerialName("cree_le") val creeLe: String = "",
    val retire: Boolean = false,
    val signalements: List<String> = emptyList(),
)

@Serializable
data class FcClasse(
    @SerialName("classe_id") val classeId: String,
    val libelle: String,
    @SerialName("fil_classe_id") val filClasseId: String? = null,
    @SerialName("fil_delegues_id") val filDeleguesId: String? = null,
    val delegues: Long = 0,
)

@Serializable
data class FcOuvrirBody(
    @SerialName("classe_id") val classeId: String,
    val nature: String,
    val titre: String,
    val message: String,
)

/** `id` : choisi par l'appli, pour réessayer sans doublon. */
@Serializable
data class FcNouveauMessage(val id: String, val corps: String)

@Serializable
data class FcCree(val id: String)

@Serializable
data class FcSourdineBody(val muet: Boolean)

@Serializable
data class FcPresenceBody(val quitte: Boolean)

@Serializable
data class FcReponsesBody(val ouvertes: Boolean)

@Serializable
data class FcSignalementBody(val motif: String)

object FilsClasse {
    val MODULE = Module("FILS_CLASSE", "Fils de classe", 84, "message")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL || c.profil == Profil.ELEVE }

    const val CORPS_MAX = 4_000

    /** Intervalle de rafraîchissement d'un fil ouvert au premier plan. */
    const val RAFRAICHIR_MS = 15_000L

    const val MESSAGE_COUPURE = "La connexion a échoué : le message n'est peut-être pas parti. Renvoyez-le sans le modifier : il ne sera pas envoyé deux fois."

    /** Motifs de signalement (les codes du serveur) et leurs libellés. */
    val MOTIFS = listOf(
        "moquerie" to "Moquerie",
        "insulte" to "Insulte",
        "menace" to "Menace",
        "contenu_choquant" to "Contenu choquant",
        "autre" to "Autre",
    )

    fun libelleMotif(code: String): String = MOTIFS.firstOrNull { it.first == code }?.second ?: "Autre"

    fun libelleNature(nature: String): String = if (nature == "delegues") "Délégués" else "Classe"

    /** Ligne secondaire de la liste. */
    fun detailFil(f: FcFil): String = listOfNotNull(
        "${libelleNature(f.nature)} ${f.classe}",
        f.extrait,
        if (f.quitte) "quitté" else null,
        if (f.clos) "clos" else null,
        if (f.muet) "en sourdine" else null,
        if (f.signalements > 0) "${f.signalements} signalement(s) à traiter" else null,
    ).joinToString(" · ")

    /** Texte d'un message : « retiré » pour tous ; ses mots restent lisibles des adultes s'il a été signalé. */
    fun texte(m: FcMessage): String = when {
        !m.retire -> m.corps
        m.corps.isEmpty() -> "Message retiré."
        else -> "Message retiré ; il disait : ${m.corps}"
    }

    fun erreurMessage(saisie: String): String? {
        val t = saisie.trim()
        return when {
            t.isEmpty() -> "Écrivez votre message."
            t.codePointCount(0, t.length) > CORPS_MAX -> "Message de $CORPS_MAX caractères au plus."
            else -> null
        }
    }

    fun intentionEnvoi(fil: String, corps: String) = "fil-classe:$fil:\u001F${corps.trim()}"
}

private const val FC = "/messagerie/classes"

suspend fun ApiClient.fcFils(): List<FcFil> = get(FC, ListSerializer(FcFil.serializer()))

suspend fun ApiClient.fcOuvrables(): List<FcClasse> = get("$FC/ouvrables", ListSerializer(FcClasse.serializer()))

suspend fun ApiClient.fcOuvrir(corps: FcOuvrirBody, cle: String? = null): FcCree =
    post(FC, json.encodeToString(FcOuvrirBody.serializer(), corps), FcCree.serializer(), cle = cle)

suspend fun ApiClient.fcDetail(id: String): FcDetail = get("$FC/${ApiClient.seg(id)}", FcDetail.serializer())

suspend fun ApiClient.fcMessages(id: String): List<FcMessage> =
    get("$FC/${ApiClient.seg(id)}/messages", ListSerializer(FcMessage.serializer()))

suspend fun ApiClient.fcEcrire(fil: String, corps: FcNouveauMessage, cle: String? = null): FcCree =
    post("$FC/${ApiClient.seg(fil)}/messages", json.encodeToString(FcNouveauMessage.serializer(), corps), FcCree.serializer(), cle = cle)

suspend fun ApiClient.fcMarquerLu(fil: String) = postSansReponse("$FC/${ApiClient.seg(fil)}/lu", "{}")

suspend fun ApiClient.fcSourdine(fil: String, muet: Boolean) =
    envoyerSansReponse("PUT", "$FC/${ApiClient.seg(fil)}/sourdine", json.encodeToString(FcSourdineBody.serializer(), FcSourdineBody(muet)))

suspend fun ApiClient.fcPresence(fil: String, quitte: Boolean) =
    envoyerSansReponse("PUT", "$FC/${ApiClient.seg(fil)}/presence", json.encodeToString(FcPresenceBody.serializer(), FcPresenceBody(quitte)))

suspend fun ApiClient.fcReponses(fil: String, ouvertes: Boolean) =
    envoyerSansReponse("PUT", "$FC/${ApiClient.seg(fil)}/reponses", json.encodeToString(FcReponsesBody.serializer(), FcReponsesBody(ouvertes)))

suspend fun ApiClient.fcClore(fil: String) = postSansReponse("$FC/${ApiClient.seg(fil)}/cloture", "{}")

suspend fun ApiClient.fcRetirer(message: String) = envoyerSansReponse("DELETE", "$FC/messages/${ApiClient.seg(message)}", null)

suspend fun ApiClient.fcSignaler(message: String, motif: String) =
    postSansReponse("$FC/messages/${ApiClient.seg(message)}/signalement", json.encodeToString(FcSignalementBody.serializer(), FcSignalementBody(motif)))

suspend fun ApiClient.fcClasserSignalements(message: String) =
    envoyerSansReponse("DELETE", "$FC/messages/${ApiClient.seg(message)}/signalement", null)
