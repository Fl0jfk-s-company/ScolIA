package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// « Mes congés et mon contrat » (socle 49, lots RH2a et RH3a ; fiche RH-M1, tranche « mes compteurs ») : mes soldes de
// congés et de repos (jours ou heures) et mes contrats, en lecture seule. Sources : `ent-types/src/paie_rh.rs`
// (`SoldeDto`, `ContratDto`) et `ent-api/src/paie_rh.rs` (`GET /rh/compteurs/moi`, `GET /rh/mes-contrats`). Le serveur
// décide de tout : le salarié est retrouvé par sa session, il ne voit que les siens. Aucune rémunération n'est lue ni
// affichée. Poser un congé = « Mes absences » (module `MES_ABSENCES`). Jamais gardé hors ligne (données de paie).

@Serializable
data class MonSolde(
    val code: String,
    val libelle: String,
    /** `jours` ou `heures`. */
    val unite: String,
    @SerialName("solde_milli") val soldeMilli: Long,
)

@Serializable
data class MonContratRh(
    val id: String,
    /** `cdi`, `cdd`, `alternance`, `vacation` ou `autre`. */
    @SerialName("type_contrat") val typeContrat: String,
    val du: String,
    val au: String? = null,
    /** `prepare`, `signe`, `en_cours`, `rompu`, `termine` ou `annule`. */
    val etat: String,
    @SerialName("quotite_effective_bps") val quotiteEffectiveBps: Int = 10000,
    @SerialName("essai_fin") val essaiFin: String? = null,
    @SerialName("fin_le") val finLe: String? = null,
)

object CheminsPaieCompteurs {
    const val SOLDES = "/rh/compteurs/moi"
    const val CONTRATS = "/rh/mes-contrats"
}

/** Mes soldes de congés et de repos. */
suspend fun ApiClient.paieMesSoldes(): List<MonSolde> =
    get(CheminsPaieCompteurs.SOLDES, ListSerializer(MonSolde.serializer()))

/** Mes contrats (avenants signés pris en compte dans la quotité). */
suspend fun ApiClient.paieMesContrats(): List<MonContratRh> =
    get(CheminsPaieCompteurs.CONTRATS, ListSerializer(MonContratRh.serializer()))

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object PaieCompteurs {
    val MODULE = Module("MES_COMPTEURS", "Congés et contrat", 193, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL }

    const val AUCUN_SOLDE = "Aucun compteur de congés n'est ouvert à votre nom."
    const val AUCUN_CONTRAT = "Aucun contrat n'est enregistré à votre nom."
    const val AIDE_CONGE = "Pour poser un congé ou une absence, ouvrez « Mes absences »."

    /** « 12,5 jours », « 1 jour », « -2 heures » : les millièmes du serveur, sans zéro inutile. */
    fun solde(s: MonSolde): String {
        val signe = if (s.soldeMilli < 0) "-" else ""
        val a = Math.abs(s.soldeMilli)
        val entier = a / 1000
        val dec = (a % 1000).toString().padStart(3, '0').trimEnd('0')
        val nombre = if (dec.isEmpty()) "$entier" else "$entier,$dec"
        val pluriel = a > 1000
        val mot = when (s.unite) {
            "jours" -> if (pluriel) "jours" else "jour"
            "heures" -> if (pluriel) "heures" else "heure"
            else -> s.unite
        }
        return "$signe$nombre $mot"
    }

    fun libelleType(code: String): String = when (code) {
        "cdi" -> "CDI"
        "cdd" -> "CDD"
        "alternance" -> "Alternance"
        "vacation" -> "Vacation"
        else -> "Contrat"
    }

    fun libelleEtat(code: String): String = when (code) {
        "prepare" -> "En préparation"
        "signe" -> "Signé"
        "en_cours" -> "En cours"
        "rompu" -> "Rompu"
        "termine" -> "Terminé"
        "annule" -> "Annulé"
        else -> "État inconnu"
    }

    fun jour(iso: String): String = if (iso.length >= 10) "${iso.substring(8, 10)}/${iso.substring(5, 7)}/${iso.substring(0, 4)}" else iso

    /** « 80 % » depuis des points de base (10 000 = 100 %). */
    fun quotite(bps: Int): String {
        val pct = bps / 100.0
        return if (bps % 100 == 0) "${bps / 100} %" else "${String.format(java.util.Locale.FRANCE, "%.1f", pct)} %"
    }

    /** « Du 01/09/2026 au 30/06/2027 · 80 % » ; sans fin pour un CDI. */
    fun periode(c: MonContratRh): String {
        val fin = c.finLe ?: c.au
        val du = "Du ${jour(c.du)}"
        return (if (fin != null) "$du au ${jour(fin)}" else "$du, sans date de fin") + " · ${quotite(c.quotiteEffectiveBps)}"
    }

    /** Les contrats à montrer : tout sauf les annulés, le plus récent d'abord. */
    fun visibles(l: List<MonContratRh>): List<MonContratRh> = l.filter { it.etat != "annule" }.sortedByDescending { it.du }
}
