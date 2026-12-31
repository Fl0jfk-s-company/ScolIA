package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// ---------- Violation de données ouverte et son horloge (socle 27, §18.3) : vue de la direction ----------
// Source : `ent-api/src/rgpd_violations.rs` (`GET /rgpd/violations`, droit `violations.gerer`), `ViolationLigneDto`.
// Lecture seule : la qualification, la décision sur le risque et la notification se font sur le web (D-003). Jamais hors ligne.

@Serializable
data class ViolationOuverte(
    val id: String,
    val reference: String,
    val intitule: String,
    @SerialName("connue_le") val connueLe: String,
    @SerialName("echeance_cnil_le") val echeanceCnilLe: String,
    @SerialName("heures_restantes") val heuresRestantes: Long = 0,
    @SerialName("en_retard") val enRetard: Boolean = false,
    val risque: String? = null,
    @SerialName("notifiee_cnil_le") val notifieeCnilLe: String? = null,
    @SerialName("non_notifiee") val nonNotifiee: Boolean = false,
    @SerialName("personnes_nombre") val personnesNombre: Int? = null,
    @SerialName("close_le") val closeLe: String? = null,
)

object ViolationsOuvertes {
    val MODULE = Module("VIOLATIONS_OUVERTES", "Violations de données", 226, "signaler")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil != Profil.FAMILLE && c.profil != Profil.ELEVE && c.a("violations.gerer")
    }

    const val AUCUNE = "Aucune violation ouverte."
    const val MENTION = "La qualification, la décision sur le risque et la notification à la CNIL se font sur le web."

    private val MOMENT = DateTimeFormatter.ofPattern("dd/MM 'à' HH:mm")

    private fun moment(iso: String): String =
        runCatching { MOMENT.format(Instant.parse(iso).atZone(ZoneId.of("Europe/Paris"))) }.getOrDefault(iso)

    /** Ouvertes d'abord par urgence : ce qui attend la CNIL (échéance la plus proche), puis le reste. */
    fun ouvertes(l: List<ViolationOuverte>): List<ViolationOuverte> =
        l.filter { it.closeLe == null }.sortedWith(
            compareBy<ViolationOuverte> { it.notifieeCnilLe != null || it.nonNotifiee }.thenBy { it.echeanceCnilLe },
        )

    fun titre(v: ViolationOuverte) = "${v.reference} · ${v.intitule}"

    /** L'horloge des 72 heures, ou ce qui l'a arrêtée. */
    fun horloge(v: ViolationOuverte): String = when {
        v.notifieeCnilLe != null -> "Notifiée à la CNIL le ${moment(v.notifieeCnilLe)}"
        v.nonNotifiee -> "Décision de ne pas notifier la CNIL"
        v.enRetard -> "Délai de 72 h dépassé (échéance le ${moment(v.echeanceCnilLe)})"
        else -> "Reste ${v.heuresRestantes} h : notifier avant le ${moment(v.echeanceCnilLe)}"
    }

    fun urgent(v: ViolationOuverte) = v.notifieeCnilLe == null && !v.nonNotifiee && (v.enRetard || v.heuresRestantes <= 24)

    fun detail(v: ViolationOuverte): String = listOfNotNull(
        "connue le ${moment(v.connueLe)}",
        v.risque?.let { "risque $it" },
        v.personnesNombre?.let { "$it personne(s) concernée(s)" },
    ).joinToString(" · ")
}

suspend fun ApiClient.violationsOuvertes(): List<ViolationOuverte> =
    get("/rgpd/violations", ListSerializer(ViolationOuverte.serializer()))
