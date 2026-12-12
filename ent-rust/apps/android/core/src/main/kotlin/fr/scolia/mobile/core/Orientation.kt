package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// ---------- Orientation (socle 37, lot OR2) : mes activités et pointage de la présence ----------
// Sources : `ent-db/src/orientation_or2.rs` (`ActiviteResume`, `ParticipationVue`), routes `ent-api/src/orientation_or2.rs`.
// Le serveur décide de tout (droits, états) ; plan, activités, public, intervenants et bilan restent sur le web (D-003).
// Un encadrant voit ses activités et ses participants ; la direction et le secrétariat voient celles de l'année courante.

/** `GET /orientation/mes-activites` : activité publiée, tenue ou au bilan. */
@Serializable
data class ActiviteOrientation(
    val id: String,
    val titre: String,
    /** Instants UTC (RFC 3339) ; affichés à l'heure de Paris. */
    val debut: String,
    val fin: String,
    val lieu: String? = null,
    @SerialName("type_libelle") val typeLibelle: String = "",
    /** `impose` ou `volontaires`. */
    @SerialName("mode_public") val modePublic: String = "impose",
    /** `publiee`, `tenue` ou `bilan`. */
    val etat: String,
    val capacite: Int? = null,
    val inscrits: Long = 0,
    @SerialName("en_attente") val enAttente: Long = 0,
)

/** `GET /orientation/activites/{id}/participations`. */
@Serializable
data class ParticipantOrientation(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val classe: String? = null,
    /** `imposee`, `volontaire` ou `attente`. */
    val inscription: String,
    /** `inconnue`, `present`, `absent` ou `excuse`. */
    val presence: String,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide. */
object Orientation {
    val PRESENCES = listOf("present", "absent", "excuse")
    private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
    private val JOUR: DateTimeFormatter = DateTimeFormatter.ofPattern("dd/MM/yyyy")
    private val HEURE: DateTimeFormatter = DateTimeFormatter.ofPattern("HH:mm")

    /** `26/05/2027 de 09:00 à 12:00` (heure de Paris) ; sur deux jours : `du … au …`. Texte reçu tel quel si illisible. */
    fun plage(debut: String, fin: String): String = try {
        val d = Instant.parse(debut).atZone(PARIS)
        val f = Instant.parse(fin).atZone(PARIS)
        if (d.toLocalDate() == f.toLocalDate()) "${d.format(JOUR)} de ${d.format(HEURE)} à ${f.format(HEURE)}"
        else "du ${d.format(JOUR)} ${d.format(HEURE)} au ${f.format(JOUR)} ${f.format(HEURE)}"
    } catch (e: Exception) {
        debut
    }

    fun libelleEtat(e: String) = when (e) {
        "publiee" -> "À venir"
        "tenue" -> "Tenue"
        "bilan" -> "Bilan fait"
        else -> e
    }

    fun libellePresence(p: String) = when (p) {
        "present" -> "Présent"
        "absent" -> "Absent"
        "excuse" -> "Absent excusé"
        else -> "Non pointé"
    }

    fun libelleInscription(i: String) = when (i) {
        "imposee" -> "Imposée"
        "volontaire" -> "Volontaire"
        else -> "Liste d'attente"
    }

    /** Le pointage s'ouvre sur une activité publiée ou tenue (le serveur refuse avant l'heure) et jamais pour la liste d'attente. */
    fun peutPointer(a: ActiviteOrientation, p: ParticipantOrientation): Boolean =
        (a.etat == "publiee" || a.etat == "tenue") && p.inscription != "attente"

    /** Pointés sur à pointer, hors liste d'attente : « 12 sur 18 pointés ». */
    fun avancement(l: List<ParticipantOrientation>): String {
        val retenus = l.filter { it.inscription != "attente" }
        val pointes = retenus.count { it.presence != "inconnue" }
        return "$pointes sur ${retenus.size} pointés"
    }

    /** Un même pointage est la même intention (clé d'idempotence rejouée si l'issue est incertaine). */
    fun intention(activite: String, eleve: String, presence: String): String = "orientation-pointage:$activite\u001F$eleve\u001F$presence"
}

// ---------- Appels ----------

suspend fun ApiClient.mesActivitesOrientation(): List<ActiviteOrientation> =
    get("/orientation/mes-activites", ListSerializer(ActiviteOrientation.serializer()))

suspend fun ApiClient.participantsOrientation(activite: String): List<ParticipantOrientation> =
    get("/orientation/activites/${ApiClient.q(activite)}/participations", ListSerializer(ParticipantOrientation.serializer()))

/** `POST …/participations/{eleve}/pointage` (alias mobile du `PUT`). */
suspend fun ApiClient.pointerOrientation(activite: String, eleve: String, presence: String, cle: String? = null): ParticipantOrientation =
    post(
        "/orientation/activites/${ApiClient.q(activite)}/participations/${ApiClient.q(eleve)}/pointage",
        """{"presence":"$presence"}""",
        ParticipantOrientation.serializer(),
        cle = cle,
    )
