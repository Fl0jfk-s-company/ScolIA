package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// « Arrêté de la paie » (socle 49, lot RH4c ; fiche RH-M1, tranche « arrêté sur mobile ») : la direction ou la gestion de la
// paie voit les périodes, le résumé des anomalies du mois, motive une anomalie et arrête la période. Sources :
// `ent-types/src/paie_rh.rs` (`PeriodeDto`, `AnomaliePeriodeDto`, `MotiverAnomalieBody`) et `ent-api/src/paie_rh_temps.rs`
// (`GET /paie/periodes`, `GET /paie/periodes/{id}/controles`, `POST …/anomalies-motivees`, `POST …/arret`).
// Le serveur décide de tout : droit `paie.arreter`, refus s'il reste une anomalie bloquante non motivée, refus de toucher
// à sa propre paie (R-RH22), variables figées une fois arrêté. Aucune rémunération n'est lue ni affichée. La réouverture,
// le calcul, les bulletins et la DSN restent sur le web (D-003). Jamais gardé hors ligne (données de paie).

@Serializable
data class PeriodePaie(
    val id: String,
    val mois: String,
    /** `ouverte` ou `arretee`. */
    val etat: String,
)

@Serializable
data class AnomaliePaie(
    val code: String,
    /** `bloquante` ou `avertissement`. */
    val gravite: String,
    @SerialName("salarie_id") val salarieId: String,
    val message: String,
    val motivee: Boolean = false,
)

@Serializable
internal data class MotiverAnomalieCorps(
    val code: String,
    @SerialName("salarie_id") val salarieId: String,
    val motif: String,
)

object CheminsArretPaie {
    const val PERIODES = "/paie/periodes"
    fun controles(id: String) = "/paie/periodes/${ApiClient.seg(id)}/controles"
    fun motivees(id: String) = "/paie/periodes/${ApiClient.seg(id)}/anomalies-motivees"
    fun arret(id: String) = "/paie/periodes/${ApiClient.seg(id)}/arret"
}

/** Les périodes de paie de l'établissement. */
suspend fun ApiClient.paiePeriodes(): List<PeriodePaie> =
    get(CheminsArretPaie.PERIODES, ListSerializer(PeriodePaie.serializer()))

/** Les anomalies d'une période, bloquantes ou avertissements. */
suspend fun ApiClient.paieControles(periode: String): List<AnomaliePaie> =
    get(CheminsArretPaie.controles(periode), ListSerializer(AnomaliePaie.serializer()))

/** Motive une anomalie (le motif est tracé) pour pouvoir arrêter. `cle` : clé d'idempotence de l'intention. */
suspend fun ApiClient.paieMotiverAnomalie(periode: String, a: AnomaliePaie, motif: String, cle: String? = null) {
    envoyerSansReponse(
        "POST",
        CheminsArretPaie.motivees(periode),
        json.encodeToString(MotiverAnomalieCorps.serializer(), MotiverAnomalieCorps(a.code, a.salarieId, motif.trim())),
        cle,
    )
}

/** Arrête la période (rejouable sans effet). Le serveur refuse s'il reste une anomalie bloquante non motivée. */
suspend fun ApiClient.paieArreter(periode: String, cle: String? = null): PeriodePaie =
    post(CheminsArretPaie.arret(periode), "{}", PeriodePaie.serializer(), cle = cle)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object ArretPaie {
    val MODULE = Module("ARRET_PAIE", "Arrêté de la paie", 194, "valide")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("paie.arreter") }

    const val AUCUNE_PERIODE = "Aucune période de paie n'est ouverte."
    const val AUCUNE_ANOMALIE = "Aucune anomalie : la période peut être arrêtée."
    const val AVERTISSEMENT_ARRET =
        "Une fois la période arrêtée, les variables sont figées : plus aucune contestation ni correction. Seule la réouverture sur le web, avec un motif tracé, les libère."
    const val AIDE_MOTIF = "Expliquez pourquoi cette anomalie ne bloque pas l'arrêté (3 à 300 caractères). Le motif est tracé."
    const val ARRETEE = "La période est arrêtée."

    private val MOIS = listOf(
        "janvier", "février", "mars", "avril", "mai", "juin",
        "juillet", "août", "septembre", "octobre", "novembre", "décembre",
    )

    /** « décembre 2026 » depuis `AAAA-MM-JJ` ; une date illisible est rendue telle quelle. */
    fun moisEnLettres(iso: String): String {
        val m = iso.substring(minOf(5, iso.length)).take(2).toIntOrNull()
        val a = iso.take(4).toIntOrNull()
        return if (m != null && a != null && m in 1..12) "${MOIS[m - 1]} $a" else iso
    }

    fun libelleEtat(code: String): String = when (code) {
        "ouverte" -> "Ouverte"
        "arretee" -> "Arrêtée"
        else -> "État inconnu"
    }

    fun libelleGravite(code: String): String = if (code == "bloquante") "Bloquante" else "Avertissement"

    /** Périodes ouvertes d'abord, puis la plus récente en premier. */
    fun trier(l: List<PeriodePaie>): List<PeriodePaie> =
        l.sortedWith(compareBy<PeriodePaie> { it.etat != "ouverte" }.thenByDescending { it.mois })

    fun bloquantesRestantes(l: List<AnomaliePaie>): Int = l.count { it.gravite == "bloquante" && !it.motivee }

    /** L'arrêt n'est proposé que sur une période ouverte sans anomalie bloquante non motivée ; le serveur reste juge. */
    fun arretable(p: PeriodePaie, anomalies: List<AnomaliePaie>): Boolean = p.etat == "ouverte" && bloquantesRestantes(anomalies) == 0

    /** « 2 anomalies bloquantes à motiver, 1 avertissement. » */
    fun resume(l: List<AnomaliePaie>): String {
        if (l.isEmpty()) return AUCUNE_ANOMALIE
        val b = bloquantesRestantes(l)
        val w = l.count { it.gravite != "bloquante" }
        val parties = mutableListOf<String>()
        if (b > 0) parties += if (b == 1) "1 anomalie bloquante à motiver" else "$b anomalies bloquantes à motiver"
        if (w > 0) parties += if (w == 1) "1 avertissement" else "$w avertissements"
        return if (b == 0) "Aucune anomalie bloquante : la période peut être arrêtée." + (if (w > 0) " (${if (w == 1) "1 avertissement" else "$w avertissements"})" else "")
        else parties.joinToString(", ") + "."
    }

    fun motifValide(motif: String): Boolean = motif.trim().length in 3..300

    fun intention(verbe: String, id: String): String = "arret-paie-$verbe:$id"
}
