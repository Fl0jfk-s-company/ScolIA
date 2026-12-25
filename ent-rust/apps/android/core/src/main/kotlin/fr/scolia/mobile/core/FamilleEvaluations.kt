package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Évaluations : relevé expliqué, ce qui vient, rattrapages (socle 21, lot V7) ----------
// Sources : `ent-types/src/evaluations_v7.rs`, `evaluations.rs` (`PeriodeReleveDto`). **Aucun calcul de moyenne ici** :
// moyennes, explications et statistiques viennent du moteur unique du serveur, en millièmes de point ; l'écran ne fait
// que les mettre en forme. Des statistiques, jamais un classement : aucun rang, aucun tri par valeur. Les données sont
// lues à chaque ouverture (la moyenne provisoire ne doit jamais être servie périmée depuis un cache).

@Serializable
data class PeriodeReleve(
    val id: String,
    /** Période de l'année correspondante : celle qu'attend le relevé (V7), pas la période de notes `id`. */
    @SerialName("periode_annee_id") val periodeAnneeId: String? = null,
    val code: String = "",
    val libelle: String,
    @SerialName("date_debut") val dateDebut: String,
    @SerialName("date_fin") val dateFin: String,
    val statut: String = "",
)

@Serializable
data class StatsFamille(
    val effectif: Int,
    @SerialName("moyenne_m") val moyenneM: Long,
    @SerialName("min_m") val minM: Long,
    @SerialName("max_m") val maxM: Long,
    @SerialName("mediane_m") val medianeM: Long? = null,
)

@Serializable
data class ResultatReleve(
    @SerialName("evaluation_id") val evaluationId: String,
    val titre: String,
    @SerialName("date_eval") val dateEval: String,
    val statut: String = "",
    val abreviation: String = "",
    @SerialName("valeur_m") val valeurM: Long? = null,
    @SerialName("bareme_m") val baremeM: Long,
    @SerialName("coef_m") val coefM: Long = 1000,
    val commentaire: String? = null,
    val stats: StatsFamille? = null,
    @SerialName("revision_possible") val revisionPossible: Boolean = false,
)

@Serializable
data class MatiereReleve(
    @SerialName("matiere_id") val matiereId: String? = null,
    @SerialName("matiere_libelle") val matiereLibelle: String,
    @SerialName("moyenne_m") val moyenneM: Long? = null,
    @SerialName("coef_m") val coefM: Long = 1000,
    @SerialName("hors_moyenne_generale") val horsMoyenneGenerale: Boolean = false,
    val explication: List<String> = emptyList(),
    val resultats: List<ResultatReleve> = emptyList(),
)

@Serializable
data class EvaluationRetiree(
    @SerialName("evaluation_id") val evaluationId: String,
    val titre: String,
    @SerialName("date_eval") val dateEval: String,
    @SerialName("matiere_libelle") val matiereLibelle: String,
    val mention: String,
)

@Serializable
data class CalendrierPeriode(
    @SerialName("date_debut") val dateDebut: String,
    @SerialName("date_fin") val dateFin: String,
    @SerialName("date_arret") val dateArret: String? = null,
    @SerialName("date_conseil") val dateConseil: String? = null,
)

/** `GET /eva/v7/eleves/{id}/releve?periode_id=`. */
@Serializable
data class ReleveV7(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("periode_id") val periodeId: String,
    @SerialName("periode_libelle") val periodeLibelle: String,
    @SerialName("echelle_m") val echelleM: Long = 20000,
    @SerialName("etat_periode") val etatPeriode: String? = null,
    val provisoire: Boolean = false,
    @SerialName("mention_provisoire") val mentionProvisoire: String? = null,
    val calendrier: CalendrierPeriode? = null,
    val matieres: List<MatiereReleve> = emptyList(),
    @SerialName("moyenne_generale_m") val moyenneGeneraleM: Long? = null,
    @SerialName("explication_generale") val explicationGenerale: List<String> = emptyList(),
    val retirees: List<EvaluationRetiree> = emptyList(),
)

@Serializable
data class EvaluationAnnoncee(
    @SerialName("evaluation_id") val evaluationId: String,
    val titre: String,
    @SerialName("date_eval") val dateEval: String,
    @SerialName("matiere_libelle") val matiereLibelle: String,
    @SerialName("bareme_m") val baremeM: Long? = null,
    @SerialName("coef_m") val coefM: Long = 1000,
)

@Serializable
data class RattrapageFamille(
    @SerialName("rattrapage_id") val rattrapageId: String,
    @SerialName("evaluation_titre") val evaluationTitre: String,
    @SerialName("matiere_libelle") val matiereLibelle: String,
    val nature: String,
    @SerialName("prevu_le") val prevuLe: String,
    val heure: String? = null,
    val lieu: String? = null,
    val modalite: String = "",
    val echeance: String,
)

@Serializable
data class DispenseFamille(
    @SerialName("matiere_libelle") val matiereLibelle: String,
    val nature: String,
    val libelle: String,
    val du: String,
    val au: String? = null,
)

/** `GET /eva/v7/eleves/{id}/a-venir`. */
@Serializable
data class AVenir(
    @SerialName("eleve_id") val eleveId: String,
    val jour: String,
    val evaluations: List<EvaluationAnnoncee> = emptyList(),
    val rattrapages: List<RattrapageFamille> = emptyList(),
    val dispenses: List<DispenseFamille> = emptyList(),
)

/** `GET /eva/v7/glossaire`. */
@Serializable
data class EntreeGlossaire(
    val categorie: String,
    val terme: String,
    val abreviation: String = "",
    val definition: String,
)

/** Mise en forme pure (testée hors Android). Aucune règle métier : le serveur décide de tout. */
object FamilleEvaluations {
    val MODULE = Module("RELEVE", "Relevé expliqué", 187, "notes")

    /** Relevé expliqué, ce qui vient et rattrapages : l'élève et la famille (le serveur refuse l'enfant sans droit aux notes). */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.ELEVE || c.profil == Profil.FAMILLE }

    /** Chemins de ce lot : aucune lecture ne doit passer par le cache hors ligne. */
    val PREFIXES_CHEMINS = listOf("/eva/v7/", "/evaluations/periodes")

    /** Millièmes de point → « 12,5 » (dixième, virgule française, arrondi au plus proche). */
    fun points(m: Long): String {
        val abs = if (m < 0) -m else m
        val dixiemes = (abs + 50) / 100
        val t = "${dixiemes / 10},${dixiemes % 10}"
        return if (m < 0 && dixiemes != 0L) "−$t" else t
    }

    /** « 14,5 » ou « — » si aucune moyenne. */
    fun moyenne(m: Long?): String = m?.let { points(it) } ?: "—"

    /** « 13,0 / 20,0 » pour une note, ou le libellé court du statut (« Abs », « Disp », « NR »…). */
    fun texteResultat(r: ResultatReleve): String = when {
        r.valeurM != null -> "${points(r.valeurM)} / ${points(r.baremeM)}"
        r.abreviation.isNotEmpty() -> r.abreviation
        else -> "—"
    }

    /** Statistiques d'une évaluation en une phrase ; la médiane n'est dite que si le serveur l'envoie. */
    fun phraseStats(s: StatsFamille): String {
        val base = "Classe (${s.effectif} élèves notés) : moyenne ${points(s.moyenneM)}, de ${points(s.minM)} à ${points(s.maxM)}"
        return s.medianeM?.let { "$base, médiane ${points(it)}" } ?: base
    }

    fun libelleNatureRattrapage(code: String): String = when (code) {
        "rattrapage" -> "Rattrapage"
        "remplacement" -> "Évaluation de remplacement"
        else -> "À passer"
    }

    fun libelleCategorieGlossaire(code: String): String = when (code) {
        "statut" -> "Statuts d'un résultat"
        "mention" -> "Mentions"
        "statistique" -> "Statistiques"
        else -> "Autres"
    }

    /** `HH:MM:SS` → `HH:MM` ; un format inattendu est rendu tel quel. */
    fun heureCourte(h: String): String = if (h.length >= 5 && h[2] == ':') h.substring(0, 5) else h

    /** La période du jour (dates ISO : la comparaison de chaînes suffit), sinon la plus récente. */
    fun periodeParDefaut(periodes: List<PeriodeReleve>, jour: String): PeriodeReleve? =
        periodes.firstOrNull { it.dateDebut <= jour && jour <= it.dateFin } ?: periodes.maxByOrNull { it.dateDebut }

    /** Y a-t-il quoi que ce soit à dire dans « ce qui vient » ? */
    fun avenirVide(a: AVenir): Boolean = a.evaluations.isEmpty() && a.rattrapages.isEmpty() && a.dispenses.isEmpty()
}

// ---------- Appels ----------

/** Périodes du relevé, désignées par la période de l'année ; celles qui n'en ont pas n'ont pas de relevé à demander. */
suspend fun ApiClient.periodesReleve(): List<PeriodeReleve> =
    get("/evaluations/periodes", ListSerializer(PeriodeReleve.serializer()))
        .mapNotNull { p -> p.periodeAnneeId?.let { p.copy(id = it) } }

suspend fun ApiClient.releveExplique(eleveId: String, periodeId: String): ReleveV7 =
    get("/eva/v7/eleves/${ApiClient.seg(eleveId)}/releve?periode_id=${ApiClient.q(periodeId)}", ReleveV7.serializer())

suspend fun ApiClient.aVenir(eleveId: String): AVenir =
    get("/eva/v7/eleves/${ApiClient.seg(eleveId)}/a-venir", AVenir.serializer())

suspend fun ApiClient.glossaire(): List<EntreeGlossaire> =
    get("/eva/v7/glossaire", ListSerializer(EntreeGlossaire.serializer()))
