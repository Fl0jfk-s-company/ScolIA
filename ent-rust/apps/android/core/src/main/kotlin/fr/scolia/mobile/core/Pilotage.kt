package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer

// « Pilotage » (socle 47, lots PI1 à PI4) : le tableau de bord de la direction et des adjoints sur mobile, en lecture seule :
// une période (mois en cours, aujourd'hui ou année scolaire), les tuiles du profil, leurs valeurs et la comparaison à la
// même période de l'an dernier. Sources : `ent-types/src/pilotage.rs` (`PeriodeLueDto`, `TableauDto`, `TuileDto`, `ValeurDto`,
// `ComparaisonDto`) ; routes `GET /pilotage/periodes?nature=` (périodes existantes, droit `pilotage.lire` : aucune n'est créée),
// `GET /pilotage/tableau?profil=&periode_id=`, `GET /pilotage/comparaison?code=&periode_id=`.
// Le serveur décide de tout : droits `pilotage.lire` / `pilotage.parametrer`, seuil k, masquage secondaire. Une cellule masquée
// n'a **aucun** nombre dans la réponse (ni numérateur, ni dénominateur, ni taux) : l'appli affiche « — » et la raison, jamais
// un zéro ni un écart chiffré (il révélerait le chiffre). Aucune donnée de personne. Jamais gardé hors ligne. Le paramétrage
// (masque, seuil, modèles, épingles), le recalcul et le catalogue complet restent sur le web.

/** Une période existante de l'établissement (`debut` et `fin` au format `AAAA-MM-JJ`, bornes comprises). */
@Serializable
data class PeriodePilotage(
    val id: String,
    /** `jour`, `semaine`, `mois`, `trimestre`, `periode_evaluation` ou `annee`. */
    val nature: String,
    val debut: String,
    val fin: String,
)

@Serializable
data class ValeurPilotage(
    @SerialName("modalite_libelle") val modaliteLibelle: String? = null,
    /** `publiable`, `masque_primaire`, `masque_secondaire`, `sans_objet` ou `incomplet`. */
    val diffusion: String,
    val numerateur: Double? = null,
    val denominateur: Double? = null,
    @SerialName("effectif_base") val effectifBase: Long? = null,
    val taux: String? = null,
    @SerialName("calcule_le") val calculeLe: String = "",
)

@Serializable
data class TuilePilotage(
    val code: String,
    val libelle: String,
    val largeur: Int = 1,
    val epinglee: Boolean = false,
    /** `null` : indisponible (masqué, absent ou pas encore calculé), jamais un zéro. */
    val valeurs: List<ValeurPilotage>? = null,
    /** « Simulation » pour un chiffre financier non officiel pendant le doublon. */
    val mention: String? = null,
)

@Serializable
data class TableauPilotage(
    val profil: String,
    @SerialName("periode_id") val periodeId: String,
    val tuiles: List<TuilePilotage> = emptyList(),
)

@Serializable
data class ComparaisonPilotage(
    val code: String,
    val actuelle: List<ValeurPilotage> = emptyList(),
    /** `null` : la période équivalente de l'an dernier n'a pas été calculée (jamais un zéro inventé). */
    @SerialName("periode_precedente_id") val periodePrecedenteId: String? = null,
    val precedente: List<ValeurPilotage> = emptyList(),
    /** Chiffres repris de l'ancien logiciel quand ScolIA n'a rien pour l'an dernier. */
    val externe: List<ValeurExterne> = emptyList(),
    val mention: String? = null,
)

@Serializable
data class ValeurExterne(val cellule: String, val valeur: Double)

/** Une alerte de vigie sur l'établissement (droit `pilotage.vigies.lire`) : un chiffre agrégé qui a franchi un seuil. */
@Serializable
data class AlertePilotage(
    val id: String,
    @SerialName("indicateur_code") val indicateurCode: String,
    /** `au_dessus` ou `en_dessous`. */
    val sens: String,
    val seuil: Double,
    val valeur: Double,
    /** `ouverte`, `accusee` ou `close`. */
    val etat: String,
    val commentaire: String? = null,
    val periode: String = "",
)

/** Logique d'écran pure (testée hors Android). Aucune règle de diffusion : le serveur masque, l'appli n'affiche que ce qu'il rend. */
object Pilotage {
    val MODULE = Module("PILOTAGE", "Pilotage", 283, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("pilotage.lire") }

    const val CHEMIN_PERIODES = "/pilotage/periodes"

    fun cheminAlertes(periode: String) = "/pilotage/alertes?periode_id=${ApiClient.q(periode)}"

    /** « Effectif au jour J : 12, au-dessus de 10 (ouverte) » ; `libelle` vient de la tuile, à défaut le code. */
    fun ligneAlerte(a: AlertePilotage, libelle: String?): String {
        val sens = if (a.sens == "au_dessus") "au-dessus de" else "en dessous de"
        val etat = when (a.etat) { "ouverte" -> "à traiter"; "accusee" -> "prise en compte"; else -> "close" }
        return "${libelle ?: a.indicateurCode} : ${nombre(a.valeur)}, $sens ${nombre(a.seuil)} ($etat)"
    }

    /** Natures de période proposées (jamais un intervalle libre) : code serveur et libellé. */
    val NATURES: List<Pair<String, String>> = listOf("mois" to "Mois en cours", "jour" to "Aujourd'hui", "annee" to "Année scolaire")

    /** Profils de tableau (identifiants du serveur) et libellés. */
    val PROFILS: List<Pair<String, String>> = listOf(
        "direction" to "Direction", "adjoint" to "Adjoint", "cpe" to "Vie scolaire",
        "secretariat" to "Secrétariat", "gestion" to "Gestion", "inclusion" to "Inclusion",
        "professeur" to "Professeur", "dpo" to "Protection des données",
    )

    const val CHEMIN_PROFILS = "/pilotage/profils"
    const val AUCUN_PROFIL = "Aucun tableau de bord n'est prévu pour votre fonction."

    /** Les profils à proposer : ceux que le serveur ouvre à la personne, dans l'ordre de l'appli. */
    fun profilsProposes(permis: List<String>): List<Pair<String, String>> = PROFILS.filter { it.first in permis }

    /** Le profil affiché : le choix s'il est permis, sinon le premier permis. */
    fun profilAffiche(choix: String, proposes: List<Pair<String, String>>): String? =
        (proposes.firstOrNull { it.first == choix } ?: proposes.firstOrNull())?.first

    const val AUCUNE_PERIODE = "Aucune période calculée pour le moment : les chiffres sont calculés chaque nuit."
    const val TABLEAU_VIDE = "Aucune tuile pour ce profil : le modèle ne contient pas encore d'indicateur disponible."
    const val NON_DISPONIBLE = "Non disponible : masqué, absent ou pas encore calculé."
    const val NON_CALCULEE = "Non calculée"
    const val MENTION =
        "Des chiffres agrégés, jamais des personnes. Une valeur calculée sur trop peu d'élèves n'est pas diffusée : elle apparaît masquée (—), jamais à zéro. Le paramétrage et le recalcul se font sur le web."

    fun cheminPeriodes(nature: String) = "$CHEMIN_PERIODES?nature=${ApiClient.q(nature)}"

    fun cheminTableau(profil: String, periode: String) =
        "/pilotage/tableau?profil=${ApiClient.q(profil)}&periode_id=${ApiClient.q(periode)}"

    fun cheminComparaison(code: String, periode: String) =
        "/pilotage/comparaison?code=${ApiClient.q(code)}&periode_id=${ApiClient.q(periode)}"

    /**
     * La période de `nature` qui contient `jour` (`AAAA-MM-JJ`) : l'année scolaire ou le mois en cours, ou ce seul jour. Si plusieurs
     * la contiennent (années voisines), la plus récente par début. `null` si le jour est illisible ou si aucune période n'est calculée
     * (jamais une période inventée : le serveur ne crée rien pour une lecture).
     */
    fun periodeDuJour(l: List<PeriodePilotage>, nature: String, jour: String): PeriodePilotage? {
        val j = jour.take(10)
        if (j.length != 10) return null
        return l.filter { it.nature == nature && it.debut.take(10) <= j && j <= it.fin.take(10) }.maxByOrNull { it.debut }
    }

    private fun bissextile(a: Int) = (a % 4 == 0 && a % 100 != 0) || a % 400 == 0

    private fun joursDuMois(a: Int, m: Int) = when (m) {
        2 -> if (bissextile(a)) 29 else 28
        4, 6, 9, 11 -> 30
        else -> 31
    }

    private fun deux(n: Int) = n.toString().padStart(2, '0')

    private fun lire(iso: String): Triple<Int, Int, Int>? {
        val p = iso.take(10).split('-')
        if (p.size != 3) return null
        val a = p[0].toIntOrNull() ?: return null
        val m = p[1].toIntOrNull() ?: return null
        val j = p[2].toIntOrNull() ?: return null
        return if (m in 1..12 && j in 1..joursDuMois(a, m)) Triple(a, m, j) else null
    }

    fun libelleNature(code: String) = NATURES.firstOrNull { it.first == code }?.second ?: code

    fun libelleProfil(code: String) = PROFILS.firstOrNull { it.first == code }?.second ?: code

    fun libelleDiffusion(d: String) = when (d) {
        "publiable" -> "Publié"
        "masque_primaire" -> "Masqué : effectif trop faible pour être diffusé"
        "masque_secondaire" -> "Masqué : protège une autre cellule masquée"
        "incomplet" -> "Source incomplète : valeur non diffusée"
        else -> "Sans objet"
    }

    private fun nombre(x: Double): String =
        if (kotlin.math.abs(x - Math.round(x)) < 1e-9) Math.round(x).toString() else String.format(java.util.Locale.ROOT, "%.1f", x).replace('.', ',')

    /** « ≈ 12 % » (taux du serveur), sinon « 12 » ou « 12 sur 80 » ; « — » et la raison pour une cellule non publiée. */
    fun phrase(v: ValeurPilotage): String {
        if (v.diffusion != "publiable") return "— (${libelleDiffusion(v.diffusion)})"
        val corps = when {
            v.taux != null -> v.taux + (v.effectifBase?.let { " (sur $it)" } ?: "")
            v.numerateur != null -> nombre(v.numerateur) + (v.denominateur?.let { " sur ${nombre(it)}" } ?: "")
            else -> "—"
        }
        return corps
    }

    /** Ligne de valeur : « Seconde : ≈ 12 % » ou seulement la phrase pour une valeur sans modalité. */
    fun ligne(v: ValeurPilotage): String = v.modaliteLibelle?.takeIf { it.isNotBlank() }?.let { "$it : ${phrase(v)}" } ?: phrase(v)

    /** « Calculé le 18/12/2026 » ; vide si la date est illisible. */
    fun calculeLe(v: ValeurPilotage): String {
        val (a, m, j) = lire(v.calculeLe) ?: return ""
        return "Calculé le ${deux(j)}/${deux(m)}/$a"
    }

    /** Les tuiles à valeurs d'abord ; l'ordre du modèle (celui du serveur) est conservé, seules les indisponibles passent après (tri stable). */
    fun trier(l: List<TuilePilotage>): List<TuilePilotage> = l.sortedBy { it.valeurs == null }

    /** Comparaison à l'an dernier, ligne à ligne par modalité ; jamais d'écart chiffré (il révélerait une cellule masquée). */
    fun lignesComparaison(c: ComparaisonPilotage): List<String> {
        val lignes = mutableListOf<String>()
        c.mention?.let { lignes += it }
        lignes += "Cette période :"
        lignes += if (c.actuelle.isEmpty()) listOf(NON_DISPONIBLE) else c.actuelle.map(::ligne)
        lignes += "Même période l'an dernier :"
        lignes += when {
            c.periodePrecedenteId == null && c.externe.isNotEmpty() ->
                c.externe.map { "${it.cellule} : ${nombre(it.valeur)} (source externe)" }
            c.periodePrecedenteId == null -> listOf(NON_CALCULEE)
            c.precedente.isEmpty() -> listOf(NON_DISPONIBLE)
            else -> c.precedente.map(::ligne)
        }
        return lignes
    }

}

// ---------- Appels ----------

/** Les périodes existantes d'une nature (droit `pilotage.lire`) ; aucune n'est créée par cette lecture. */
suspend fun ApiClient.periodesPilotage(nature: String): List<PeriodePilotage> =
    get(Pilotage.cheminPeriodes(nature), ListSerializer(PeriodePilotage.serializer()))

/** Les profils de tableau que la personne peut ouvrir (le serveur refuse les autres). */
suspend fun ApiClient.profilsPilotage(): List<String> = get(Pilotage.CHEMIN_PROFILS, ListSerializer(String.serializer()))

/** Le tableau de bord d'un profil pour une période : les tuiles et leurs valeurs diffusables. */
suspend fun ApiClient.tableauPilotage(profil: String, periode: String): TableauPilotage =
    get(Pilotage.cheminTableau(profil, periode), TableauPilotage.serializer())

/** Une valeur comparée à la même période de l'an dernier (`null` quand l'an dernier n'est pas calculé). */
suspend fun ApiClient.comparaisonPilotage(code: String, periode: String): ComparaisonPilotage =
    get(Pilotage.cheminComparaison(code, periode), ComparaisonPilotage.serializer())

/** Les alertes de vigie pour une période ; vide pour un compte sans le droit (le serveur seul décide). */
suspend fun ApiClient.alertesPilotage(periode: String): List<AlertePilotage> =
    try {
        get(Pilotage.cheminAlertes(periode), ListSerializer(AlertePilotage.serializer()))
    } catch (e: ErreurApi.Interdit) {
        emptyList()
    }
