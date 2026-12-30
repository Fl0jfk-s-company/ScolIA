package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Familles sans réponse et contacts tracés, côté vie scolaire (socle 12, AS5 mobile) ----------
// Sources : `ent-db/src/assiduite_as5.rs` (`EpisodeSansReponse`, `TracerContact`, `ContactAsd`), `ent-api/src/assiduite_familles.rs`
// (`GET /assiduite/relances/sans-reponse`, `POST /assiduite/contacts`). Le droit `assiduite.suivre` (établissement) ouvre la file
// des épisodes sans réponse et la trace d'un contact (téléphone, SMS, courriel, rencontre, courrier) avec son issue. La note
// interne n'est jamais visible de la famille ni du professeur (R-AS22). Courriers, validation et poste restent sur le web (D-003).
// Le nom de l'élève vient de la fiche allégée ; sans droit sur la fiche, la ligne reste « Élève » (aucune fuite, aucune erreur).

@Serializable
data class EpisodeSansReponse(
    @SerialName("absence_id") val absenceId: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("jour_debut") val jourDebut: String,
    @SerialName("jour_fin") val jourFin: String,
    @SerialName("derniere_etape") val derniereEtape: String = "",
    @SerialName("courrier_en_cours") val courrierEnCours: Boolean = false,
)

/** Un épisode et le nom de l'élève (ou « Élève » quand la fiche n'est pas lisible). */
data class LigneSansReponse(val episode: EpisodeSansReponse, val nom: String)

@Serializable
data class TracerContactBody(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("absence_id") val absenceId: String? = null,
    val canal: String,
    val sens: String = "sortant",
    val issue: String,
    val note: String? = null,
)

@Serializable
data class ContactTrace(val id: String)

object RelancesFamilles {
    const val NOTE_MAX = 300

    val CANAUX: List<Pair<String, String>> = listOf(
        "telephone" to "Téléphone", "sms" to "SMS", "courriel" to "Courriel", "rencontre" to "Rencontre", "courrier" to "Courrier",
    )

    val ISSUES: List<Pair<String, String>> = listOf(
        "joint" to "Famille jointe",
        "message_laisse" to "Message laissé",
        "ne_repond_pas" to "Ne répond pas",
        "numero_faux" to "Numéro faux",
        "envoye" to "Envoyé",
        "rencontre_faite" to "Rencontre faite",
    )

    fun libelleCanal(c: String) = CANAUX.firstOrNull { it.first == c }?.second ?: c
    fun libelleIssue(i: String) = ISSUES.firstOrNull { it.first == i }?.second ?: i

    private fun date(j: String) = j.take(10).split('-').reversed().joinToString("/")

    fun periode(e: EpisodeSansReponse) = if (e.jourDebut == e.jourFin) "Le ${date(e.jourDebut)}" else "Du ${date(e.jourDebut)} au ${date(e.jourFin)}"

    fun libelleEtape(e: String) = when (e) {
        "" -> "Aucune relance"
        "sans_reponse" -> "Sans réponse"
        "proposition_sans_motif" -> "Proposée « sans motif »"
        else -> e.replace('_', ' ').replaceFirstChar { it.uppercase() }
    }

    fun detail(e: EpisodeSansReponse) = buildString {
        append(periode(e)).append(" · ").append(libelleEtape(e.derniereEtape))
        if (e.courrierEnCours) append(" · courrier en cours")
    }

    /** Les absences les plus anciennes d'abord (ordre stable à égalité). */
    fun ordonner(l: List<LigneSansReponse>) = l.sortedBy { it.episode.jourDebut }

    fun erreurNote(note: String): String? = if (note.trim().length > NOTE_MAX) "La note est trop longue." else null

    fun corps(e: EpisodeSansReponse, canal: String, issue: String, note: String) = TracerContactBody(
        eleveId = e.eleveId,
        absenceId = e.absenceId,
        canal = canal,
        issue = issue,
        note = note.trim().ifEmpty { null },
    )

    fun intention(c: TracerContactBody) = "asd-contact:${c.absenceId ?: ""}:${c.canal}:${c.issue}:${c.note ?: ""}"
}

// ---------- Appels ----------

suspend fun ApiClient.episodesSansReponse(): List<EpisodeSansReponse> =
    get("/assiduite/relances/sans-reponse", ListSerializer(EpisodeSansReponse.serializer()))

/** Épisodes avec le nom de l'élève ; une fiche illisible ne bloque rien. */
suspend fun ApiClient.lignesSansReponse(): List<LigneSansReponse> =
    episodesSansReponse().map { e ->
        val nom = try { ficheEleve(e.eleveId).let { "${it.prenom} ${it.nom}" } } catch (x: ErreurApi.Interdit) { "Élève" } catch (x: ErreurApi.Introuvable) { "Élève" }
        LigneSansReponse(e, nom)
    }

suspend fun ApiClient.tracerContact(corps: TracerContactBody, cle: String? = null): ContactTrace =
    post("/assiduite/contacts", json.encodeToString(TracerContactBody.serializer(), corps), ContactTrace.serializer(), cle = cle)

// ---------- Module (registre) ----------

/** « Familles à relancer » (socle 12, AS5) : la vie scolaire voit les absences sans réponse et trace ses contacts avec les familles. */
val MODULE_RELANCES_FAMILLES = Module("RELANCES_FAMILLES", "Familles à relancer", 242, "relances")

val DECLARATION_RELANCES_FAMILLES = declarer(MODULE_RELANCES_FAMILLES) {
    it.profil == Profil.PERSONNEL && it.aEtablissement("assiduite.suivre")
}

// ---------- Qualifier une absence d'élève (socle 12, AS3) ----------

@Serializable
data class EpisodeAQualifier(
    val id: String,
    @SerialName("eleve_label") val eleve: String? = null,
    @SerialName("jour_debut") val jourDebut: String,
    @SerialName("jour_fin") val jourFin: String,
    val version: Int,
)

@Serializable
data class QualifierBody(val qualification: String, val version: Int)

object Qualifications {
    val CHOIX = listOf("reputee_legitime" to "Motif légitime", "excuse_valable" to "Excuse valable", "non_valable" to "Motif non retenu", "sans_motif" to "Sans motif")

    fun libelle(code: String) = CHOIX.firstOrNull { it.first == code }?.second ?: code
}

/** File de la vie scolaire (droit `absences.lire_motif` : le serveur refuse les autres). */
suspend fun ApiClient.episodesAQualifier(): List<EpisodeAQualifier> =
    get("/assiduite/episodes?limite=50", ListSerializer(EpisodeAQualifier.serializer()))

suspend fun ApiClient.qualifierEpisode(id: String, corps: QualifierBody, cle: String? = null) {
    postSansReponse("/assiduite/episodes/${ApiClient.seg(id)}/qualification", json.encodeToString(QualifierBody.serializer(), corps), cle)
}
