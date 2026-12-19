package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// « Pilotage » (socle 47, lots PI1 à PI4) : le tableau de bord de la direction et des adjoints sur mobile, en lecture seule :
// une période (mois en cours, aujourd'hui ou année scolaire), les tuiles du profil, leurs valeurs et la comparaison à la
// même période de l'an dernier. Sources : `ent-types/src/pilotage.rs` (`TableauDto`, `TuileDto`, `ValeurDto`, `ComparaisonDto`,
// `PeriodeDto`) et `ent-types/src/referentiel_admin.rs` (`AnneeStatutDto`) ; routes `GET /referentiel/annees-statut`,
// `POST /pilotage/periodes` (ouvre ou retrouve la période, idempotent), `GET /pilotage/tableau?profil=&periode_id=`,
// `GET /pilotage/comparaison?code=&periode_id=`.
// Le serveur décide de tout : droits `pilotage.lire` / `pilotage.parametrer`, seuil k, masquage secondaire. Une cellule masquée
// n'a **aucun** nombre dans la réponse (ni numérateur, ni dénominateur, ni taux) : l'appli affiche « — » et la raison, jamais
// un zéro ni un écart chiffré (il révélerait le chiffre). Aucune donnée de personne. Jamais gardé hors ligne. Le paramétrage
// (masque, seuil, modèles, épingles), le recalcul et le catalogue complet restent sur le web.

@Serializable
data class AnneePilotage(
    val id: String,
    val libelle: String,
    @SerialName("date_debut") val dateDebut: String,
    @SerialName("date_fin") val dateFin: String,
    val courante: Boolean = false,
)

@Serializable
data class PeriodePilotage(val id: String)

@Serializable
internal data class OuvrirPeriodeCorps(
    @SerialName("annee_id") val anneeId: String,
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
)

/** Logique d'écran pure (testée hors Android). Aucune règle de diffusion : le serveur masque, l'appli n'affiche que ce qu'il rend. */
object Pilotage {
    val MODULE = Module("PILOTAGE", "Pilotage", 136, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("pilotage.lire") }

    const val CHEMIN_ANNEES = "/referentiel/annees-statut"
    const val CHEMIN_PERIODES = "/pilotage/periodes"

    /** Natures de période proposées (jamais un intervalle libre) : code serveur et libellé. */
    val NATURES: List<Pair<String, String>> = listOf("mois" to "Mois en cours", "jour" to "Aujourd'hui", "annee" to "Année scolaire")

    /** Profils de tableau (identifiants du serveur) et libellés. */
    val PROFILS: List<Pair<String, String>> = listOf(
        "direction" to "Direction", "adjoint" to "Adjoint", "cpe" to "Vie scolaire",
        "secretariat" to "Secrétariat", "gestion" to "Gestion", "inclusion" to "Inclusion",
    )

    const val AUCUNE_ANNEE = "Aucune année scolaire courante : le pilotage n'est pas disponible."
    const val HORS_ANNEE = "Cette période n'est pas dans l'année scolaire courante."
    const val TABLEAU_VIDE = "Aucune tuile pour ce profil : le modèle ne contient pas encore d'indicateur disponible."
    const val NON_DISPONIBLE = "Non disponible : masqué, absent ou pas encore calculé."
    const val NON_CALCULEE = "Non calculée"
    const val MENTION =
        "Des chiffres agrégés, jamais des personnes. Une valeur calculée sur trop peu d'élèves n'est pas diffusée : elle apparaît masquée (—), jamais à zéro. Le paramétrage et le recalcul se font sur le web."

    fun cheminTableau(profil: String, periode: String) =
        "/pilotage/tableau?profil=${ApiClient.q(profil)}&periode_id=${ApiClient.q(periode)}"

    fun cheminComparaison(code: String, periode: String) =
        "/pilotage/comparaison?code=${ApiClient.q(code)}&periode_id=${ApiClient.q(periode)}"

    /** L'année scolaire courante, ou à défaut la plus récente par date de début. */
    fun anneeCourante(l: List<AnneePilotage>): AnneePilotage? = l.firstOrNull { it.courante } ?: l.maxByOrNull { it.dateDebut }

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

    /**
     * Bornes (début, fin) d'une période : l'année scolaire entière, le mois civil entier de `jour`, ou ce seul `jour`.
     * `null` si la nature est inconnue, le jour illisible ou le jour hors de l'année (le serveur revérifie).
     */
    fun bornes(nature: String, annee: AnneePilotage, jour: String): Pair<String, String>? {
        val (a, m, _) = lire(jour) ?: return null
        val j = jour.take(10)
        if (nature != "annee" && (j < annee.dateDebut.take(10) || j > annee.dateFin.take(10))) return null
        return when (nature) {
            "annee" -> annee.dateDebut.take(10) to annee.dateFin.take(10)
            "jour" -> j to j
            "mois" -> "$a-${deux(m)}-01" to "$a-${deux(m)}-${deux(joursDuMois(a, m))}"
            else -> null
        }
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
        lignes += "Cette période :"
        lignes += if (c.actuelle.isEmpty()) listOf(NON_DISPONIBLE) else c.actuelle.map(::ligne)
        lignes += "Même période l'an dernier :"
        lignes += when {
            c.periodePrecedenteId == null -> listOf(NON_CALCULEE)
            c.precedente.isEmpty() -> listOf(NON_DISPONIBLE)
            else -> c.precedente.map(::ligne)
        }
        return lignes
    }

    fun intention(nature: String, jour: String) = "pilotage-periode:$nature:$jour"
}

// ---------- Appels ----------

/** Les années scolaires de l'établissement (droit de lecture du référentiel, jugé par le serveur). */
suspend fun ApiClient.anneesPilotage(): List<AnneePilotage> =
    get(Pilotage.CHEMIN_ANNEES, ListSerializer(AnneePilotage.serializer()))

/** Ouvre ou retrouve une période (idempotent ; droit `pilotage.parametrer`). */
suspend fun ApiClient.ouvrirPeriodePilotage(annee: AnneePilotage, nature: String, debut: String, fin: String, cle: String? = null): PeriodePilotage =
    post(
        Pilotage.CHEMIN_PERIODES,
        json.encodeToString(OuvrirPeriodeCorps.serializer(), OuvrirPeriodeCorps(annee.id, nature, debut, fin)),
        PeriodePilotage.serializer(),
        cle = cle,
    )

/** Le tableau de bord d'un profil pour une période : les tuiles et leurs valeurs diffusables. */
suspend fun ApiClient.tableauPilotage(profil: String, periode: String): TableauPilotage =
    get(Pilotage.cheminTableau(profil, periode), TableauPilotage.serializer())

/** Une valeur comparée à la même période de l'an dernier (`null` quand l'an dernier n'est pas calculé). */
suspend fun ApiClient.comparaisonPilotage(code: String, periode: String): ComparaisonPilotage =
    get(Pilotage.cheminComparaison(code, periode), ComparaisonPilotage.serializer())
