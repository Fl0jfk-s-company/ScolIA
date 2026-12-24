package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// ---------- Discipline (socle 13, lot D11) : faits concernant l'enfant, vus par la famille ----------
// Source : `ent-api/src/discipline.rs` (`faits_famille`), `ent-discipline/src/projections.rs` (`FaitFamille`). Le serveur ne rend un
// fait qu'une fois qu'un texte a été rédigé pour la famille, et seulement la part de **son** enfant : jamais le texte interne,
// jamais un autre élève. Les libellés sont déjà en mots simples côté serveur. Lecture seule ; rien en cache hors ligne.

@Serializable
data class FaitFamille(
    @SerialName("incident_id") val incidentId: String,
    @SerialName("survenu_le") val survenuLe: String,
    val lieu: String = "",
    val categories: List<String> = emptyList(),
    /** « mis en cause », « victime » ou « concerné ». */
    val place: String = "",
    val texte: String? = null,
    val suite: String? = null,
    /** « En cours de traitement » ou « Traité ». */
    val etat: String = "",
)

object FaitsFamille {
    private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
    private val JOUR: DateTimeFormatter = DateTimeFormatter.ofPattern("dd/MM/yyyy").withZone(PARIS)

    fun instant(iso: String): Instant? = runCatching { Instant.parse(iso) }.getOrNull()

    /** Le plus récent d'abord. */
    fun ordonner(l: List<FaitFamille>) = l.sortedByDescending { instant(it.survenuLe) ?: Instant.EPOCH }

    fun titre(f: FaitFamille): String {
        val jour = instant(f.survenuLe)?.let { JOUR.format(it) } ?: f.survenuLe
        return "Fait du $jour" + if (f.place.isBlank()) "" else " · ${f.place}"
    }

    fun detail(f: FaitFamille): String = listOf(f.lieu, f.categories.joinToString(", "), f.etat).filter { it.isNotBlank() }.joinToString(" · ")

    fun complements(f: FaitFamille): List<String> = buildList {
        f.texte?.trim()?.takeIf { it.isNotEmpty() }?.let { add(it) }
        f.suite?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Suite : $it") }
    }

    const val MENTION = "Seuls les faits pour lesquels l'établissement a rédigé un texte à votre intention sont affichés."
}

suspend fun ApiClient.faitsFamille(eleveId: String): List<FaitFamille> =
    get("/eleves/${ApiClient.seg(eleveId)}/discipline/faits", ListSerializer(FaitFamille.serializer()))
