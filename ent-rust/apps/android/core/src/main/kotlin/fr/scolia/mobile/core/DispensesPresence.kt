package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Dispenses de présence vues par la famille (socle 12, lot AS8) ----------
// Sources : `ent-db/src/assiduite_as8.rs` (`DispenseVue`), route `GET /assiduite/dispenses/famille?eleve_id=`. Lecture seule :
// une dispense de présence est une décision de l'établissement (jamais une inaptitude médicale : aucune donnée de santé ici).
// Le serveur refuse (404) un compte sans lien avec l'élève. La demande d'une dispense se fait sur le web (D-003).

@Serializable
data class DispensePresenceFamille(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    val portee: String = "",
    val cible: String? = null,
    val debut: String = "",
    val fin: String = "",
    @SerialName("presence_requise") val presenceRequise: Boolean = false,
    val intitule: String? = null,
    val origine: String = "decision",
    val etat: String = "active",
)

/** Logique d'écran pure (testée hors Android). */
object DispensesPresence {
    const val MESSAGE_VIDE = "Aucune dispense de présence n'est en cours ou prévue."
    const val RAPPEL = "Une dispense de présence est une décision de l'établissement. Elle n'a rien à voir avec un certificat médical d'inaptitude."

    /** « 2026-10-05 » → « 05/10/2026 » ; une date illisible est rendue telle quelle. */
    fun date(iso: String): String {
        val m = Regex("^(\\d{4})-(\\d{2})-(\\d{2})").find(iso) ?: return iso
        return "${m.groupValues[3]}/${m.groupValues[2]}/${m.groupValues[1]}"
    }

    fun periode(d: DispensePresenceFamille) = if (d.debut == d.fin) "le ${date(d.debut)}" else "du ${date(d.debut)} au ${date(d.fin)}"

    fun presence(d: DispensePresenceFamille) =
        if (d.presenceRequise) "présent en cours, dispensé de pratique" else "dispensé de venir : l'absence n'est pas comptée"

    fun etat(d: DispensePresenceFamille) = when (d.etat) { "active" -> "en cours"; "close" -> "terminée"; else -> "annulée" }

    /** « Piscine du jeudi · EPS · du 14/12/2026 au 28/01/2027 : dispensé de venir… (en cours) ». */
    fun ligne(d: DispensePresenceFamille): String {
        val quoi = listOfNotNull(d.intitule, d.cible).filter { it.isNotBlank() }.joinToString(" · ").ifEmpty { "Dispense" }
        return "$quoi · ${periode(d)} : ${presence(d)} (${etat(d)})"
    }

    /** En cours d'abord, puis la plus récente. */
    fun tri(l: List<DispensePresenceFamille>): List<DispensePresenceFamille> =
        l.sortedWith(compareBy<DispensePresenceFamille> { it.etat != "active" }.thenByDescending { it.debut })
}

suspend fun ApiClient.dispensesPresenceFamille(eleveId: String): List<DispensePresenceFamille> =
    get("/assiduite/dispenses/famille?eleve_id=${ApiClient.seg(eleveId)}", ListSerializer(DispensePresenceFamille.serializer()))
