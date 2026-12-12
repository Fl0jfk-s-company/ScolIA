package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject

// ---------- Écrire à la famille d'un élève, côté personnel (socle 16, lots M0b et M2 ; MQ-120, MB6c) ----------
// Sources : `ent-api/src/messagerie_m2_m4.rs` (`GET /messagerie/eleves/{id}/destinataires`), `ent-api/src/routes.rs`
// (`POST /messages/fils`, `OuvrirFilBody`), `ent-db/src/msg_m2.rs` (`ApercuDestinataires`), `msg_matrice.rs` (`Decision`,
// `Refus`). Le personnel choisit l'élève ; **le logiciel calcule les destinataires** (matrice « qui peut écrire à qui »,
// un fil par foyer, responsables exclus jamais nommés). L'appli montre l'aperçu **avant** d'écrire et demande une
// confirmation nominative ; le serveur juge de nouveau à l'envoi et son message est affiché tel quel. Jamais en cache.

@Serializable
data class DestinataireApercu(
    @SerialName("nom_affiche") val nomAffiche: String,
    val lien: String = "",
    val raison: String = "",
)

/** Un fil sera créé par foyer. */
@Serializable
data class ConversationApercu(val numero: Int = 1, val destinataires: List<DestinataireApercu> = emptyList())

/**
 * `GET /messagerie/eleves/{id}/destinataires`. `decision` est l'énumération du serveur sérialisée telle quelle
 * (`{"Permis":…}` ou `{"Refuse":…}`) : l'appli ne lit que **permis ou non**, jamais la cause (R-M6).
 */
@Serializable
data class ApercuDestinataires(
    @SerialName("eleve_id") val eleveId: String,
    val decision: JsonElement = JsonNull,
    @SerialName("destinataire_est_l_eleve") val destinataireEstLEleve: Boolean = false,
    val conversations: List<ConversationApercu> = emptyList(),
    val exclus: Int = 0,
)

/** Corps de `POST /messages/fils` ; `urgence_motif` (direction, plage calme) n'est jamais envoyé depuis le mobile. */
@Serializable
data class NouveauFilBody(
    @SerialName("eleve_id") val eleveId: String,
    val sujet: String,
    val message: String,
)

/** 201 : le fil ouvert et, pour un élève à plusieurs foyers, les autres fils créés. Le reste de la réponse n'est pas lu. */
@Serializable
data class FilOuvert(
    val fil: MsgFil,
    @SerialName("autres_fils") val autresFils: List<String> = emptyList(),
    @SerialName("remise_prevue_le") val remisePrevueLe: String? = null,
)

object EcrireFamille {
    const val MAX_SUJET = 200
    const val MAX_MESSAGE = 20_000

    /** Aucune lecture ni écriture ne passe par le cache hors ligne. */
    const val PREFIXE_CHEMINS = "/messagerie/"

    const val MESSAGE_COUPURE = "La connexion a échoué : le message n'est peut-être pas parti. Renvoyez-le sans le modifier (il ne sera pas envoyé deux fois) ou vérifiez dans vos messages."
    const val REFUS = "Vous ne pouvez pas écrire à la famille de cet élève."

    fun net(s: String): String = s.replace("\r\n", "\n").replace('\r', '\n').trim()

    private fun longueur(s: String) = s.codePointCount(0, s.length)

    fun permis(a: ApercuDestinataires): Boolean = (a.decision as? JsonObject)?.containsKey("Permis") == true && a.conversations.isNotEmpty()

    fun nbDestinataires(a: ApercuDestinataires): Int = a.conversations.sumOf { it.destinataires.size }

    /** « Foyer 1 : Mme Durand (mère), M. Durand (père) » ; un seul foyer : sans numéro. */
    fun lignesDestinataires(a: ApercuDestinataires): List<String> = a.conversations.map { c ->
        val noms = c.destinataires.joinToString(", ") { d -> d.nomAffiche + d.lien.trim().takeIf { it.isNotEmpty() }?.let { " ($it)" }.orEmpty() }
        if (a.conversations.size > 1) "Foyer ${c.numero} : $noms" else noms
    }

    fun resume(a: ApercuDestinataires, prenomEleve: String): String = when {
        !permis(a) -> REFUS
        a.destinataireEstLEleve -> "Élève majeur : votre message sera adressé à $prenomEleve lui-même."
        a.conversations.size > 1 -> "${a.conversations.size} conversations seront ouvertes, une par foyer."
        else -> "Une conversation sera ouverte avec la famille de $prenomEleve."
    }

    /** Les exclusions sont agrégées, sans nom ni cause. */
    fun mentionExclus(a: ApercuDestinataires): String? =
        if (a.exclus > 0) "${a.exclus} responsable${if (a.exclus > 1) "s" else ""} ne recevr${if (a.exclus > 1) "ont" else "a"} pas ce message." else null

    fun erreur(sujet: String, message: String): String? {
        val s = net(sujet)
        if (s.isEmpty()) return "Donnez un objet à votre message."
        if (longueur(s) > MAX_SUJET) return "Objet de $MAX_SUJET caractères au plus."
        val m = net(message)
        if (m.isEmpty()) return "Écrivez votre message."
        if (longueur(m) > MAX_MESSAGE) return "Message de $MAX_MESSAGE caractères au plus."
        return null
    }

    fun corps(eleveId: String, sujet: String, message: String) = NouveauFilBody(eleveId, net(sujet), net(message))

    /** Même élève, même texte : même clé tant que l'issue est incertaine (aucun message en double). */
    fun intention(c: NouveauFilBody) = "ecrire-famille:${c.eleveId}:${c.sujet}\u001F${c.message}"

    fun libelleEnvoye(r: FilOuvert): String = when (val n = 1 + r.autresFils.size) {
        1 -> "Votre message est envoyé."
        else -> "Votre message est envoyé dans $n conversations (une par foyer)."
    } + if (r.remisePrevueLe != null) " Il sera remis aux familles à la fin de la plage calme." else ""
}

suspend fun ApiClient.apercuDestinataires(eleveId: String): ApercuDestinataires =
    get("/messagerie/eleves/${ApiClient.seg(eleveId)}/destinataires", ApercuDestinataires.serializer())

/** `cle` : même clé pour le même message tant que l'issue est incertaine (voir `ClesIntention`). */
suspend fun ApiClient.ecrireALaFamille(corps: NouveauFilBody, cle: String? = null): FilOuvert =
    post("/messages/fils", json.encodeToString(NouveauFilBody.serializer(), corps), FilOuvert.serializer(), cle = cle)

// ---------- Module (registre) ----------

/** Écrire à la famille d'un élève (socle 16) : le logiciel calcule les destinataires (matrice), un fil par foyer. Personnel. */
val MODULE_ECRIRE_FAMILLE = Module("ECRIRE_FAMILLE", "Écrire à une famille", 220, "message")

val DECLARATION_ECRIRE_FAMILLE = declarer(MODULE_ECRIRE_FAMILLE) { c ->
    c.profil == Profil.PERSONNEL && c.a("messagerie.eleve") && c.a("eleves.annuaire")
}
