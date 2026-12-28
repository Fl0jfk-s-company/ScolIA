package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// ---------- « Je voudrais parler à quelqu'un » (socle 36, lot SO4, côté élève ; SOC-150, SOC-152, SOC-158, SOC-160) ----------
// Sources : `ent-db/src/suivi_so4.rs` (`MaDemande`, `ReponseDemande`, `RdvEleve`, `AdulteProposable`), `ent-api/src/suivi_so4.rs`
// (`POST /suivi/demandes`, `GET /suivi/demandes/mes-demandes`, `GET /suivi/demandes/adultes`, `POST /suivi/rdv/{id}/reponse`).
// **Aucun motif exigé** ; le message est facultatif ; les parents ne sont pas prévenus. Les numéros d'urgence passent avant le
// formulaire. Le serveur juge qui voit quoi (R-SOC11) : l'élève voit le statut, les réponses et ses rendez-vous, jamais les suites
// internes. Aucune lecture ni écriture ne passe par le cache hors ligne. Reste sur le web : tout le traitement côté professionnel.

@Serializable
data class ReponseDemande(val le: String, val texte: String)

@Serializable
data class RdvEleve(val id: String, val debut: String, val fin: String, val etat: String)

/** `GET /suivi/demandes/mes-demandes` : une demande de l'élève, avec son statut, les réponses et les rendez-vous proposés. */
@Serializable
data class MaDemande(
    val id: String,
    @SerialName("destinataire_type") val destinataireType: String,
    @SerialName("pour_camarade") val pourCamarade: Boolean = false,
    val le: String,
    @SerialName("prise_le") val priseLe: String? = null,
    @SerialName("cloturee_le") val clotureeLe: String? = null,
    val reponses: List<ReponseDemande> = emptyList(),
    @SerialName("rendez_vous") val rendezVous: List<RdvEleve> = emptyList(),
)

/** `GET /suivi/demandes/adultes` : un adulte de confiance que l'élève peut choisir. */
@Serializable
data class AdulteProposable(@SerialName("agent_id") val agentId: String, val nom: String)

/** Corps de `POST /suivi/demandes`. */
@Serializable
data class DemandeBody(
    @SerialName("destinataire_type") val destinataireType: String,
    @SerialName("destinataire_agent_id") val destinataireAgentId: String? = null,
    @SerialName("pour_camarade") val pourCamarade: Boolean = false,
    val message: String? = null,
)

@Serializable
data class CreeSuivi(val id: String)

@Serializable
data class ReponseRdvBody(val accepter: Boolean)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object ParlerQuelquun {
    const val MESSAGE_MAX = 5_000

    /** Réponse humaine préécrite affichée avant l'envoi (CSOC-28) : aucune analyse du contenu. */
    val URGENCE: List<Pair<String, String>> = listOf(
        "15" to "SAMU, si tu es en danger maintenant",
        "3114" to "Prévention du suicide (gratuit, 24 h sur 24)",
        "3018" to "Cyberharcèlement et violences numériques (gratuit)",
    )

    const val CONFIDENTIALITE = "Tes parents ne sont pas prévenus de ta demande. Personne ne te demande de raison. Seule la personne à qui tu écris lit ton message."

    val DESTINATAIRES: List<Pair<String, String>> = listOf(
        "psy" to "La psychologue",
        "social" to "L'assistant social",
        "infirmerie" to "L'infirmerie",
        "cpe" to "La vie scolaire (CPE)",
        "adulte_confiance" to "Un adulte de confiance",
    )

    fun libelleDestinataire(code: String) = DESTINATAIRES.firstOrNull { it.first == code }?.second ?: "Destinataire inconnu"

    /**
     * Les choix proposés : ceux de l'établissement (liste vide : inconnue, tous ; le serveur juge) ; l'adulte de
     * confiance seulement si l'établissement en a désigné.
     */
    fun destinatairesProposes(avecAdultes: Boolean, proposes: List<String> = emptyList()) = DESTINATAIRES.filter {
        (proposes.isEmpty() || it.first in proposes) && (avecAdultes || it.first != "adulte_confiance")
    }

    private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
    private val FORMAT: DateTimeFormatter = DateTimeFormatter.ofPattern("dd/MM/yyyy 'à' HH:mm").withZone(PARIS)

    fun dateHeure(iso: String): String = runCatching { FORMAT.format(Instant.parse(iso)) }.getOrDefault(iso)

    /** Aucun motif ; un adulte de confiance se choisit dans la liste ; message au plus 5 000 caractères. Renvoie l'erreur éventuelle. */
    fun erreur(destinataire: String, adulteChoisi: Boolean, message: String): String? = when {
        destinataire == "adulte_confiance" && !adulteChoisi -> "Choisis l'adulte de confiance dans la liste."
        message.trim().length > MESSAGE_MAX -> "Le message est trop long."
        else -> null
    }

    fun corps(destinataire: String, adulteId: String?, pourCamarade: Boolean, message: String): DemandeBody =
        DemandeBody(
            destinataireType = destinataire,
            destinataireAgentId = if (destinataire == "adulte_confiance") adulteId else null,
            pourCamarade = pourCamarade,
            message = message.trim().ifEmpty { null },
        )

    /** Clé d'idempotence : la même demande rejouée après une coupure ne crée pas de doublon. */
    fun intention(c: DemandeBody) = "suivi-demande:${c.destinataireType}:${c.destinataireAgentId ?: ""}:${c.pourCamarade}:${c.message ?: ""}"

    fun statut(d: MaDemande): String = when {
        d.clotureeLe != null -> "Terminée"
        d.priseLe != null -> "Lue le ${dateHeure(d.priseLe)}"
        else -> "Envoyée, pas encore lue"
    }

    fun titre(d: MaDemande) = libelleDestinataire(d.destinataireType) + if (d.pourCamarade) " · pour un camarade" else ""

    fun libelleRdv(r: RdvEleve): String = "Rendez-vous le ${dateHeure(r.debut)}" + if (r.etat == "propose") " (à confirmer)" else " (confirmé)"

    /** Seul un rendez-vous proposé se confirme ou se refuse. */
    fun repondable(r: RdvEleve) = r.etat == "propose"

    /** Les plus récentes d'abord. */
    fun ordonner(l: List<MaDemande>) = l.sortedByDescending { it.le }
}

// ---------- Appels ----------

suspend fun ApiClient.mesDemandesSuivi(): List<MaDemande> =
    get("/suivi/demandes/mes-demandes", ListSerializer(MaDemande.serializer()))

/** `GET /suivi/demandes/destinataires` : les destinataires que l'établissement propose. */
suspend fun ApiClient.destinatairesSuivi(): List<String> =
    get("/suivi/demandes/destinataires", ListSerializer(String.serializer()))

suspend fun ApiClient.adultesDeConfiance(): List<AdulteProposable> =
    get("/suivi/demandes/adultes", ListSerializer(AdulteProposable.serializer()))

suspend fun ApiClient.faireDemandeSuivi(corps: DemandeBody, cle: String? = null): CreeSuivi =
    post("/suivi/demandes", json.encodeToString(DemandeBody.serializer(), corps), CreeSuivi.serializer(), cle = cle)

/** `POST /suivi/rdv/{id}/reponse` (204) : l'élève confirme ou refuse un rendez-vous proposé. */
suspend fun ApiClient.repondreRdvSuivi(id: String, accepter: Boolean, cle: String? = null) {
    envoyerSansReponse("POST", "/suivi/rdv/${ApiClient.seg(id)}/reponse", json.encodeToString(ReponseRdvBody.serializer(), ReponseRdvBody(accepter)), cle)
}

// ---------- Module (registre) ----------

/** « Parler à quelqu'un » (socle 36, SO4) : l'élève demande, sans motif, à parler à un adulte de l'établissement. */
val MODULE_PARLER = Module("PARLER", "Parler à quelqu'un", 230, "message")

val DECLARATION_PARLER = declarer(MODULE_PARLER) { it.profil == Profil.ELEVE && it.aEtablissement("suivi.demande.emettre") }
