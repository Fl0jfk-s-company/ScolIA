package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeParseException
import java.util.Locale

// « Mon service » (socle 49, lots RH3a, RH23 et RH24, écran RH-M1) : mes compteurs (congés, heures), mes engagements et qui me paie,
// mon état de service du mois avec la contestation d'une ligne. Le serveur décide de tout (`ent-api/src/paie_rh.rs`,
// `paie_rh23.rs`, `paie_rh24.rs`) : le salarié est retrouvé par sa session, il ne voit que ses propres données. **Jamais de montant**,
// aucune donnée médicale (la nature d'une ligne est une liste fermée). Jamais mis en cache hors ligne. Fichier à part (extensions).

// ---------- Modèles (copie de `ent-types::paie_rh`) ----------

@Serializable
data class MonSolde(
    val code: String,
    val libelle: String,
    val unite: String,
    @SerialName("solde_milli") val soldeMilli: Long,
)

@Serializable
data class MonEngagement(
    @SerialName("nature_engagement") val natureEngagement: String,
    val du: String,
    val au: String? = null,
    @SerialName("regime_juridique") val regimeJuridique: String? = null,
    @SerialName("payeur_type") val payeurType: String? = null,
    val traitement: String? = null,
    val confirme: Boolean = false,
)

@Serializable
data class LigneEtatService(
    val id: String,
    @SerialName("engagement_id") val engagementId: String,
    @SerialName("nature_code") val natureCode: String,
    val du: String,
    val au: String,
    @SerialName("heures_centiemes") val heuresCentiemes: Long? = null,
    val quantite: Long? = null,
    val origine: String,
)

@Serializable
data class MonEtatService(
    @SerialName("etat_id") val etatId: String,
    val mois: String,
    val etat: String,
    val lignes: List<LigneEtatService> = emptyList(),
)

@Serializable
data class MaContestationEtat(
    val id: String,
    @SerialName("etat_id") val etatId: String,
    @SerialName("ligne_id") val ligneId: String? = null,
    val objet: String,
    val traitee: Boolean = false,
    val reponse: String? = null,
)

@Serializable
internal data class ContesterEtatBody(
    @SerialName("ligne_id") val ligneId: String?,
    val objet: String,
)

// ---------- Appels ----------

object CheminsPaieMonService {
    const val COMPTEURS = "/rh/compteurs/moi"
    const val ENGAGEMENTS = "/rh/moi/engagements"
    fun etatService(mois: String) = "/rh/moi/etat-service?mois=${ApiClient.seg(mois)}"
    fun contestation(etat: String) = "/rh/etats/${ApiClient.seg(etat)}/contestations"
}

/** Mes compteurs (congés payés, heures annualisées…), soldes en millièmes. */
suspend fun ApiClient.paieMesCompteurs(): List<MonSolde> =
    get(CheminsPaieMonService.COMPTEURS, ListSerializer(MonSolde.serializer()))

/** Mes engagements et qui me paie, sans aucun montant. */
suspend fun ApiClient.paieMesEngagements(): List<MonEngagement> =
    try {
        get(CheminsPaieMonService.ENGAGEMENTS, ListSerializer(MonEngagement.serializer()))
    } catch (e: ErreurApi.Introuvable) {
        emptyList() // le serveur répond 404 quand le salarié n'a aucun engagement
    }

/** Mon état de service d'un mois (premier jour du mois, `AAAA-MM-01`), avant arrêté. */
suspend fun ApiClient.paieMonEtatService(mois: String): List<MonEtatService> =
    try {
        get(CheminsPaieMonService.etatService(mois), ListSerializer(MonEtatService.serializer()))
    } catch (e: ErreurApi.Introuvable) {
        emptyList() // 404 du serveur = aucun état préparé ce mois-ci
    }

/** Je conteste une ligne de mon état de service. `cle` : même intention rejouée = même clé d'idempotence. */
suspend fun ApiClient.paieContesterEtat(etat: String, ligne: String?, objet: String, cle: String? = null): MaContestationEtat =
    post(
        CheminsPaieMonService.contestation(etat),
        json.encodeToString(ContesterEtatBody.serializer(), ContesterEtatBody(ligne, objet.trim())),
        MaContestationEtat.serializer(),
        cle = cle,
    )

// ---------- Logique d'écran (mêmes textes que le web) ----------

object PaieMonService {
    const val AUCUN_COMPTEUR = "Aucun compteur n'est ouvert à votre nom pour le moment."
    const val AUCUN_ENGAGEMENT = "Aucun engagement n'est enregistré à votre nom."
    const val AUCUN_ETAT = "Aucun état de service n'est préparé à votre nom pour ce mois."
    const val REGIME_NON_FIXE = "Le régime de cet engagement n'est pas encore fixé : voyez le secrétariat."
    const val CONTESTATION_ENVOYEE = "Votre contestation est enregistrée : la gestion va vous répondre."
    const val AIDE_CONTESTATION = "Expliquez ce qui ne va pas (3 à 300 caractères). Rien n'est modifié tant que la gestion n'a pas répondu."
    const val ETAT_FIGE = "Cet état est arrêté : il ne se modifie plus. Voyez la gestion pour toute correction."

    private val MOIS = listOf(
        "janvier", "février", "mars", "avril", "mai", "juin",
        "juillet", "août", "septembre", "octobre", "novembre", "décembre",
    )

    private val FORMAT = DateTimeFormatter.ofPattern("d MMMM yyyy", Locale.FRENCH)

    /** « décembre 2026 » depuis `AAAA-MM-JJ` ; une date illisible est rendue telle quelle. */
    fun moisEnLettres(iso: String): String = try {
        val d = LocalDate.parse(iso)
        "${MOIS[d.monthValue - 1]} ${d.year}"
    } catch (e: DateTimeParseException) {
        iso
    }

    /** « 3 décembre 2026 » ; une date illisible est rendue telle quelle. */
    fun date(iso: String): String = try {
        LocalDate.parse(iso).format(FORMAT)
    } catch (e: DateTimeParseException) {
        iso
    }

    /** Premier jour du mois de `jour`, au format `AAAA-MM-01`. */
    fun premierDuMois(jour: LocalDate): String = jour.withDayOfMonth(1).toString()

    /** Premier jour du mois précédent `AAAA-MM-01` ; une date illisible est rendue telle quelle. */
    fun moisPrecedent(iso: String): String = try {
        LocalDate.parse(iso).withDayOfMonth(1).minusMonths(1).toString()
    } catch (e: DateTimeParseException) {
        iso
    }

    /** Premier jour du mois suivant. */
    fun moisSuivant(iso: String): String = try {
        LocalDate.parse(iso).withDayOfMonth(1).plusMonths(1).toString()
    } catch (e: DateTimeParseException) {
        iso
    }

    /** Solde en millièmes : « 12,5 jours », « -3,25 heures ». Un jour ou une heure au singulier à 1 exactement. */
    fun phraseSolde(s: MonSolde): String {
        val signe = if (s.soldeMilli < 0) "-" else ""
        val a = Math.abs(s.soldeMilli)
        val entier = a / 1000
        val reste = (a % 1000).toString().padStart(3, '0').trimEnd('0')
        val nombre = if (reste.isEmpty()) "$entier" else "$entier,$reste"
        val unite = when (s.unite) {
            "jours" -> if (a == 1000L) "jour" else "jours"
            "heures" -> if (a == 1000L) "heure" else "heures"
            else -> s.unite
        }
        return "$signe$nombre $unite"
    }

    fun libelleNature(code: String): String = when (code) {
        "aed" -> "Assistant d'éducation"
        "aesh" -> "Accompagnant d'élèves en situation de handicap"
        "maitre_contractuel" -> "Maître contractuel"
        "maitre_delegue" -> "Maître délégué"
        "salarie_ogec" -> "Salarié de l'OGEC"
        "agent_collectivite" -> "Agent de la collectivité"
        "benevole" -> "Bénévole"
        else -> code.replace('_', ' ')
    }

    fun libelleRegime(code: String): String = when (code) {
        "droit_prive_ccn" -> "Droit privé, convention collective"
        "droit_prive_code_travail" -> "Droit privé, Code du travail"
        "droit_public_contractuel" -> "Contractuel de droit public"
        "agent_public_etat" -> "Agent public de l'État"
        "fonctionnaire_territorial" -> "Fonctionnaire territorial"
        "maitre_agree_contrat_simple" -> "Maître agréé, contrat simple"
        "volontaire" -> "Volontaire"
        "benevole" -> "Bénévole"
        else -> code.replace('_', ' ')
    }

    fun libellePayeur(code: String): String = when (code) {
        "organisme_gestion" -> "l'organisme de gestion (OGEC)"
        "etat_rectorat" -> "l'État (rectorat)"
        "etat_dsden" -> "l'État (DSDEN)"
        "eple_mutualisateur" -> "l'EPLE mutualisateur"
        "eple_lui_meme" -> "l'EPLE lui-même"
        "dgfip_paye_a_facon" -> "la DGFiP (paye à façon)"
        "collectivite" -> "la collectivité"
        "aucun" -> "personne (pas de rémunération)"
        else -> code.replace('_', ' ')
    }

    fun libelleTraitement(code: String): String = when (code) {
        "paie" -> "ScolIA calcule la paie"
        "suivi_etat" -> "ScolIA suit et transmet un état à l'employeur payeur"
        "suivi" -> "ScolIA suit seulement"
        "rien" -> "Aucun traitement"
        else -> "Traitement inconnu"
    }

    /** Une phrase, sans montant, de qui me paie ; invite à voir le secrétariat tant que le régime n'est pas fixé. */
    fun phraseEngagement(e: MonEngagement): String {
        val r = e.regimeJuridique
        val p = e.payeurType
        val t = e.traitement
        return if (r != null && p != null && t != null) {
            "${libelleRegime(r)} · payé par ${libellePayeur(p)} · ${libelleTraitement(t)}"
        } else {
            REGIME_NON_FIXE
        }
    }

    fun phrasePeriode(e: MonEngagement): String =
        if (e.au != null) "du ${date(e.du)} au ${date(e.au)}" else "depuis le ${date(e.du)}"

    fun libelleEtat(code: String): String = when (code) {
        "prepare" -> "Préparé"
        "controle" -> "Contrôlé"
        "arrete" -> "Arrêté"
        "remis" -> "Remis"
        "accuse" -> "Accusé de réception reçu"
        else -> "État inconnu"
    }

    fun libelleNatureLigne(code: String): String = when (code) {
        "service_fait" -> "Service fait"
        "absence" -> "Absence"
        "conge_paye" -> "Congé payé"
        "greve" -> "Grève"
        "autorisation_absence" -> "Autorisation d'absence"
        "formation" -> "Formation"
        "hse" -> "Heures supplémentaires effectives"
        "suppleance" -> "Suppléance"
        else -> "Autre"
    }

    /** « Absence du 3 décembre 2026 au 4 décembre 2026 · 3,50 h » ; une seule date si la ligne tient en un jour. */
    fun phraseLigne(l: LigneEtatService): String {
        val periode = if (l.du == l.au) "le ${date(l.du)}" else "du ${date(l.du)} au ${date(l.au)}"
        val h = l.heuresCentiemes?.let { " · ${it / 100},${(it % 100).toString().padStart(2, '0')} h" }.orEmpty()
        val q = l.quantite?.let { " · quantité $it" }.orEmpty()
        return "${libelleNatureLigne(l.natureCode)} $periode$h$q"
    }

    /** On ne conteste que tant que l'état n'est pas arrêté. */
    fun contestable(e: MonEtatService): Boolean = e.etat == "prepare" || e.etat == "controle"

    /** Objet libre : 3 à 300 caractères (le serveur revérifie). */
    fun objetValide(o: String): Boolean = o.trim().length in 3..300
}
