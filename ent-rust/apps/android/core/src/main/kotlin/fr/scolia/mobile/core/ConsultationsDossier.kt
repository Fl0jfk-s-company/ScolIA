package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// ---------- Consultations du dossier (socle 27, lot G4-1 ; §11.2, §18.3) ----------
// Sources : `ent-api/src/acces_traces.rs` (`GET /acces/consultations`), `ent-types/src/acces_traces.rs`.
// La famille voit, pour chaque enfant dont elle est titulaire, qui (fonction et service, jamais le nom), quand, quoi et le motif
// d'une consultation hors périmètre ; l'élève majeur voit son dossier. L'appli ne calcule aucun droit ni aucune exclusion.
// Jamais en cache hors ligne.

@Serializable
data class LigneConsultation(
    val le: String,
    val fonction: String = "",
    val service: String = "",
    val nature: String = "",
    val section: String = "",
    val motif: String? = null,
    val mention: String? = null,
)

@Serializable
data class JourConsultations(val jour: String, val lignes: List<LigneConsultation> = emptyList())

@Serializable
data class DossierConsulte(
    @SerialName("sujet_type") val sujetType: String,
    @SerialName("sujet_id") val sujetId: String,
    val libelle: String = "",
    val total: Long = 0,
    val jours: List<JourConsultations> = emptyList(),
)

@Serializable
data class ConsultationsDossierVue(val depuis: String = "", val dossiers: List<DossierConsulte> = emptyList())

object ConsultationsDossier {
    val MODULE = Module("CONSULTATIONS_DOSSIER", "Qui a consulté le dossier", 225, "valide")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE || c.profil == Profil.ELEVE }

    const val MENTION = "L'année scolaire en cours et la précédente. Seules la fonction et le service sont indiqués, jamais le nom."
    const val AUCUN = "Aucun dossier à afficher."

    private val HEURE = DateTimeFormatter.ofPattern("HH:mm")

    fun titre(d: DossierConsulte): String = when {
        d.sujetType == "agent" -> "Mon dossier d'agent"
        d.libelle.isBlank() -> "Dossier de l'élève"
        else -> "Dossier de ${d.libelle.trim()}"
    }

    fun synthese(total: Long): String = when (total) {
        0L -> "Aucune consultation sur la période."
        1L -> "1 consultation sur la période."
        else -> "$total consultations sur la période."
    }

    fun qui(l: LigneConsultation): String {
        l.mention?.let { return it }
        val parties = listOf(l.fonction.trim(), l.service.trim()).filter { it.isNotEmpty() }
        return if (parties.isEmpty()) "Personnel de l'établissement" else parties.joinToString(" · ")
    }

    fun quoi(l: LigneConsultation): String =
        "${l.nature} · ${l.section}" + (l.motif?.let { " — motif : $it" } ?: "")

    /** « 14:05 », heure de Paris ; un instant illisible est rendu vide. */
    fun heure(iso: String): String =
        runCatching { HEURE.format(Instant.parse(iso).atZone(ZoneId.of("Europe/Paris"))) }.getOrDefault("")
}

suspend fun ApiClient.consultationsDossier(): ConsultationsDossierVue =
    get("/acces/consultations", ConsultationsDossierVue.serializer())
