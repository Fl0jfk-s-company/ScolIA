package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlin.math.abs

// « Mes bulletins » (socle 49, lot RH16) : la liste de mes bulletins validés et le détail de l'un d'eux, en lecture seule.
//
// Le serveur décide de tout (`ent-api/src/paie_rh16.rs`) : le salarié est retrouvé par sa session, seuls les bulletins d'un
// calcul validé sortent, chaque ouverture du détail est journalisée côté serveur, rien d'interne (entrées du calcul,
// empreinte, coût employeur) ne sort. Ce fichier copie les DTO (`ent-types/src/paie_rh16.rs`), appelle les deux routes et
// porte les textes de l'écran. Jamais mis en cache hors ligne : données de paie. PDF et dépôt au coffre : lot suivant.

// ---------- Modèles (copie de `ent-types::paie_rh16`) ----------

@Serializable
data class MonBulletinResume(
    val id: String,
    val numero: String,
    val annee: Int,
    val mois: Int,
    @SerialName("brut_centimes") val brutCentimes: Long,
    @SerialName("net_a_payer_centimes") val netAPayerCentimes: Long,
)

@Serializable
data class MaLigneBulletin(
    val rubrique: String,
    val nature: String,
    @SerialName("base_centimes") val baseCentimes: Long,
    @SerialName("taux_sal_pm") val tauxSalPm: Long? = null,
    @SerialName("montant_sal_centimes") val montantSalCentimes: Long,
)

@Serializable
data class MonBulletin(
    val resume: MonBulletinResume,
    @SerialName("total_cotisations_sal_centimes") val totalCotisationsSalCentimes: Long,
    @SerialName("net_social_centimes") val netSocialCentimes: Long,
    @SerialName("net_imposable_centimes") val netImposableCentimes: Long,
    @SerialName("pas_centimes") val pasCentimes: Long,
    @SerialName("pas_taux_pm") val pasTauxPm: Long,
    @SerialName("net_avant_pas_centimes") val netAvantPasCentimes: Long,
    val lignes: List<MaLigneBulletin> = emptyList(),
)

// ---------- Appels ----------

object CheminsPaieBulletins {
    const val LISTE = "/rh/moi/bulletins"
    fun detail(id: String) = "/rh/moi/bulletins/${ApiClient.seg(id)}"

    /** Le bulletin en PDF (RH16b), téléchargé en octets par `paieMonBulletinPdf`. */
    fun pdf(id: String) = "/rh/moi/bulletins/${ApiClient.seg(id)}/pdf"
}

/** Mes bulletins, le plus récent d'abord. Jamais mis en cache hors ligne. */
suspend fun ApiClient.paieMesBulletins(): List<MonBulletinResume> =
    get(CheminsPaieBulletins.LISTE, ListSerializer(MonBulletinResume.serializer()))

/** Le détail d'un de mes bulletins (l'ouverture est journalisée par le serveur). */
suspend fun ApiClient.paieMonBulletin(id: String): MonBulletin =
    get(CheminsPaieBulletins.detail(id), MonBulletin.serializer())

/** Mon bulletin en PDF (RH16b) : octets en mémoire, jamais journalisés ni mis en cache ; l'ouverture est journalisée par le serveur. */
suspend fun ApiClient.paieMonBulletinPdf(id: String): ByteArray = getOctets(CheminsPaieBulletins.pdf(id))

// ---------- Logique d'écran ----------

object PaieBulletins {
    const val AUCUN_BULLETIN = "Aucun bulletin pour le moment. Ils apparaissent ici une fois la paie du mois validée."
    const val CONFIDENTIEL = "Ce bulletin n'est visible que par vous. Chaque ouverture est enregistrée."

    private val MOIS = listOf(
        "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août",
        "septembre", "octobre", "novembre", "décembre",
    )

    /** « décembre 2026 » ; un mois hors 1 à 12 est rendu en chiffres. */
    fun periode(annee: Int, mois: Int): String =
        if (mois in 1..12) "${MOIS[mois - 1]} $annee" else "$mois/$annee"

    /** `152000` → « 1 520,00 € » (espaces simples, virgule décimale, signe moins devant). */
    fun euros(centimes: Long): String {
        val signe = if (centimes < 0) "-" else ""
        val abs = abs(centimes)
        val entier = (abs / 100).toString().reversed().chunked(3).joinToString(" ").reversed()
        val dec = (abs % 100).toString().padStart(2, '0')
        return "$signe$entier,$dec €"
    }

    /** Taux en millionièmes → « 6,9 % » (`69000` → 6,90 %, deux décimales au plus, zéros inutiles ôtés). */
    fun taux(pm: Long): String {
        val centiemes = pm / 100 // 69000 → 690 (= 6,90 %)
        val entier = centiemes / 100
        val dec = (centiemes % 100).toString().padStart(2, '0').trimEnd('0')
        return (if (dec.isEmpty()) "$entier" else "$entier,$dec") + " %"
    }

    fun libelleRubrique(code: String): String = when (code) {
        "salaire_base" -> "Salaire de base"
        "vieillesse_plafonnee" -> "Retraite de base (plafonnée)"
        "vieillesse_deplafonnee" -> "Retraite de base (déplafonnée)"
        "maladie" -> "Maladie"
        "csg_deductible" -> "CSG déductible"
        "csg_non_deductible" -> "CSG non déductible"
        "crds" -> "CRDS"
        else -> code.replace('_', ' ').replaceFirstChar { it.uppercase() }
    }

    fun libelleNature(code: String): String = when (code) {
        "gain" -> "Gains"
        "cotisation" -> "Cotisations salariales"
        "reduction" -> "Réductions"
        "non_soumis" -> "Éléments non soumis"
        "retenue" -> "Retenues"
        else -> "Autres"
    }

    /** Lignes regroupées par nature, dans l'ordre d'apparition (le serveur trie déjà). */
    fun groupes(b: MonBulletin): List<Pair<String, List<MaLigneBulletin>>> =
        b.lignes.groupBy { it.nature }.map { (n, l) -> libelleNature(n) to l }

    /** « Net à payer : 1 520,00 € », première ligne d'une carte de la liste. */
    fun titreListe(r: MonBulletinResume): String = periode(r.annee, r.mois)

    fun detailListe(r: MonBulletinResume): String = "Brut ${euros(r.brutCentimes)} · Net à payer ${euros(r.netAPayerCentimes)}"
}
