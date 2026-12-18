package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.LocalDate
import java.time.format.DateTimeParseException

// « Mes variables de paie » (socle 49, lots RH4a à RH4c, écran RH-M1) : les éléments variables du mois qui me concernent
// (heures, absences, retenues, primes) et la contestation d'une variable, tant que la période est ouverte.
//
// Le serveur décide de tout (`ent-api/src/paie_rh_temps.rs`) : le salarié est retrouvé par sa session, il ne voit que ses
// propres variables, une variable d'un autre est « introuvable ». Aucune rémunération, aucun NIR ni IBAN. Jamais mis en
// cache hors ligne (données de paie). Fichier à part (fonctions d'extension).

// ---------- Modèles (copie de `ent-types::paie_rh`) ----------

@Serializable
data class MaPeriodePaie(
    val id: String,
    val mois: String,
    val etat: String,
)

@Serializable
data class MaVariablePaie(
    val id: String,
    @SerialName("rubrique_libelle") val rubriqueLibelle: String,
    val unite: String,
    val quantite: Long,
    val regularisation: Boolean = false,
    @SerialName("source_type") val sourceType: String,
    val etat: String,
)

@Serializable
data class MaContestationPaie(
    val id: String,
    val etat: String,
    val reponse: String? = null,
)

@Serializable
internal data class ContesterPaieBody(val motif: String)

// ---------- Appels ----------

object CheminsPaieVariables {
    const val PERIODES = "/paie/mes-periodes"
    fun variables(periode: String) = "/paie/periodes/${ApiClient.seg(periode)}/mes-variables"
    fun contestation(variable: String) = "/paie/variables/${ApiClient.seg(variable)}/contestation"
}

/** Les périodes où j'ai des variables, la plus récente d'abord. */
suspend fun ApiClient.paieMesPeriodes(): List<MaPeriodePaie> =
    get(CheminsPaieVariables.PERIODES, ListSerializer(MaPeriodePaie.serializer()))

/** Mes variables d'une période. */
suspend fun ApiClient.paieMesVariables(periode: String): List<MaVariablePaie> =
    get(CheminsPaieVariables.variables(periode), ListSerializer(MaVariablePaie.serializer()))

/** Je conteste une variable qui me concerne. `cle` : même intention rejouée = même clé d'idempotence. */
suspend fun ApiClient.paieContester(variable: String, motif: String, cle: String? = null): MaContestationPaie =
    post(
        CheminsPaieVariables.contestation(variable),
        json.encodeToString(ContesterPaieBody.serializer(), ContesterPaieBody(motif.trim())),
        MaContestationPaie.serializer(),
        cle = cle,
    )

// ---------- Logique d'écran (mêmes textes que le web) ----------

object PaieVariables {
    const val AUCUNE_VARIABLE = "Aucun élément variable n'est enregistré à votre nom pour le moment."
    const val SANS_DOSSIER = "Votre dossier RH n'est pas encore ouvert. Voyez le secrétariat."
    const val MOIS_ARRETE = "Ce mois est arrêté : les variables ne peuvent plus être contestées."
    const val CONTESTATION_ENVOYEE = "Votre contestation est enregistrée : la gestion va vous répondre."
    const val AIDE_CONTESTATION = "Expliquez ce qui ne va pas (3 à 300 caractères). Rien n'est modifié tant que la gestion n'a pas répondu."

    private val MOIS = listOf(
        "janvier", "février", "mars", "avril", "mai", "juin",
        "juillet", "août", "septembre", "octobre", "novembre", "décembre",
    )

    /** « décembre 2026 » depuis `AAAA-MM-JJ` ; une date illisible est rendue telle quelle. */
    fun moisEnLettres(iso: String): String = try {
        val d = LocalDate.parse(iso)
        "${MOIS[d.monthValue - 1]} ${d.year}"
    } catch (e: DateTimeParseException) {
        iso
    }

    fun libelleEtatPeriode(code: String): String = when (code) {
        "ouverte" -> "Ouverte"
        "arretee" -> "Arrêtée"
        else -> "État inconnu"
    }

    fun libelleEtatVariable(code: String): String = when (code) {
        "brouillon" -> "À valider"
        "validee" -> "Validée"
        "annulee" -> "Annulée"
        else -> "État inconnu"
    }

    fun libelleSource(code: String): String = when (code) {
        "absp_element" -> "Absence ou élément de paie"
        "rh_heure" -> "Heure déclarée"
        "decision" -> "Décision de la direction"
        "manuelle" -> "Saisie à la main"
        else -> "Source inconnue"
    }

    /** « 12,50 € », « -30,00 € ». */
    fun euros(centimes: Long): String {
        val signe = if (centimes < 0) "-" else ""
        val a = Math.abs(centimes)
        return "$signe${a / 100},${(a % 100).toString().padStart(2, '0')} €"
    }

    /** Quantité selon l'unité : `heure` et `jour` en millièmes, `centimes` en euros. */
    fun phraseQuantite(unite: String, q: Long): String {
        val signe = if (q < 0) "-" else ""
        val a = Math.abs(q)
        return when (unite) {
            "heure" -> "$signe${a / 1000},${((a % 1000) / 10).toString().padStart(2, '0')} h"
            "jour" -> "$signe${a / 1000},${(a % 1000).toString().padStart(3, '0')} j"
            "centimes" -> euros(q)
            else -> q.toString()
        }
    }

    /** Contestable tant que la période est ouverte et que la variable n'est pas annulée. */
    fun contestable(periode: MaPeriodePaie, v: MaVariablePaie): Boolean = periode.etat == "ouverte" && v.etat != "annulee"

    /** Motif libre : 3 à 300 caractères (le serveur revérifie). */
    fun motifValide(m: String): Boolean = m.trim().length in 3..300

    fun titre(v: MaVariablePaie): String =
        if (v.regularisation) "${v.rubriqueLibelle} (régularisation d'un mois précédent)" else v.rubriqueLibelle
}
