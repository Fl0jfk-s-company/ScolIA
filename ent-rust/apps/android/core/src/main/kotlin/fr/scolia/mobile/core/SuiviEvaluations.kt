package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Suivi des évaluations : élèves en difficulté d'un cours et évaluations à publier (socle 21, V10 et V11) ----------
// Sources : `ent-types/src/evaluations_v11.rs` (`AlertesCoursDto`, `EleveCoursAlerteDto`, `AlerteDto`), `evaluations_v10.rs`
// (`NonPublieesDto`, `NonPublieeDto`) et leurs routes `/eva/v11/cours/{id}/alertes`, `/eva/v10/non-publiees`.
// Lecture seule. **Aucun calcul de moyenne ni de seuil ici** : le serveur décide des alertes (règles déterministes, jamais de
// score ni de classement, R-V40) et de qui voit quoi (professeur du cours, direction). Le journal des consultations est écrit
// par le serveur. Réglage des seuils, alertes de classe, suites humaines, harmonisation et statistiques : web (D-003).
// Rien n'est gardé hors ligne : ce sont des données d'élèves en difficulté.

@Serializable
data class AlerteEleve(
    val regle: String = "",
    val libelle: String,
    /** Phrases factuelles écrites par le serveur (« Moyenne du cours : 6,50, sous le seuil de 8 »). */
    val faits: List<String> = emptyList(),
)

@Serializable
data class EleveCoursEnAlerte(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    @SerialName("moyenne_cours_m") val moyenneCoursM: Long? = null,
    val alertes: List<AlerteEleve> = emptyList(),
)

@Serializable
data class AlertesCours(
    @SerialName("cours_id") val coursId: String,
    @SerialName("cours_libelle") val coursLibelle: String,
    @SerialName("periode_id") val periodeId: String,
    val effectif: Int = 0,
    /** Élèves dont la moyenne du cours est sous le seuil. */
    @SerialName("sous_seuil") val sousSeuil: Int = 0,
    val eleves: List<EleveCoursEnAlerte> = emptyList(),
    /** Rappel écrit par le serveur : ces alertes aident à repérer, elles ne décident de rien. */
    val mention: String = "",
)

@Serializable
data class EvaluationNonPubliee(
    @SerialName("evaluation_id") val evaluationId: String,
    @SerialName("date_eval") val dateEval: String,
    val jours: Long = 0,
    @SerialName("cours_id") val coursId: String,
    @SerialName("cours_libelle") val coursLibelle: String,
    val titre: String,
    @SerialName("resultats_saisis") val resultatsSaisis: Long = 0,
    @SerialName("en_cours_de_correction") val enCoursDeCorrection: Boolean = false,
    @SerialName("publication_programmee") val publicationProgrammee: Boolean = false,
)

@Serializable
data class EvaluationsNonPubliees(
    val jour: String,
    @SerialName("delai_jours") val delaiJours: Long = 0,
    /** De la plus ancienne à la plus récente. */
    val evaluations: List<EvaluationNonPubliee> = emptyList(),
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object SuiviEvaluations {
    const val PREFIXE_CHEMINS = "/eva/"

    val MODULE_ALERTES = Module("ALERTES_COURS", "Élèves en difficulté", 330, "liste")
    val MODULE_NON_PUBLIEES = Module("EVALUATIONS_NON_PUBLIEES", "Évaluations à publier", 331, "liste")

    /** Un professeur voit les élèves de ses propres cours (le serveur refuse tout autre cours). */
    val DECLARATION_ALERTES: DeclarationModule = declarer(MODULE_ALERTES) { c -> c.profil == Profil.PERSONNEL && c.enseigne }

    /** Même droit que le serveur : la direction (verrouillage des périodes, établissement entier). */
    val DECLARATION_NON_PUBLIEES: DeclarationModule =
        declarer(MODULE_NON_PUBLIEES) { c -> c.profil == Profil.PERSONNEL && c.aEtablissement("periodes.verrouiller") }

    /** Moyenne en millièmes de point → « 12,50 » ; « — » si elle n'existe pas (le serveur ne la calcule pas toujours). */
    fun moyenne(m: Long?): String {
        if (m == null) return "—"
        val centiemes = Math.floorDiv(Math.abs(m) + 5, 10L)
        val signe = if (m < 0) "-" else ""
        return "$signe${centiemes / 100},${(centiemes % 100).toString().padStart(2, '0')}"
    }

    /** La période qui contient le jour, sinon la dernière commencée, sinon la première. */
    fun periodeParDefaut(periodes: List<PeriodeEva>, jour: String): PeriodeEva? =
        periodes.firstOrNull { it.contient(jour) }
            ?: periodes.filter { it.dateDebut <= jour }.maxByOrNull { it.dateDebut }
            ?: periodes.minByOrNull { it.dateDebut }

    fun resume(a: AlertesCours): String = when {
        a.effectif == 0 -> "Aucun élève dans ce cours sur la période."
        a.sousSeuil == 0 -> "Aucun élève sous le seuil sur ${a.effectif}."
        a.sousSeuil == 1 -> "1 élève sous le seuil sur ${a.effectif}."
        else -> "${a.sousSeuil} élèves sous le seuil sur ${a.effectif}."
    }

    /** Élèves à montrer : ceux qui ont au moins une alerte, par nom (jamais classés par moyenne). */
    fun elevesEnAlerte(a: AlertesCours): List<EleveCoursEnAlerte> =
        a.eleves.filter { it.alertes.isNotEmpty() }.sortedWith(compareBy({ it.nom.lowercase() }, { it.prenom.lowercase() }))

    fun nomComplet(e: EleveCoursEnAlerte): String = "${e.prenom} ${e.nom}".trim()

    fun jour(iso: String): String = if (iso.length >= 10) "${iso.substring(8, 10)}/${iso.substring(5, 7)}/${iso.substring(0, 4)}" else iso

    fun retard(e: EvaluationNonPubliee): String = when {
        e.jours <= 0 -> "du jour"
        e.jours == 1L -> "depuis 1 jour"
        else -> "depuis ${e.jours} jours"
    }

    fun etat(e: EvaluationNonPubliee): String = when {
        e.publicationProgrammee -> "Publication programmée"
        e.enCoursDeCorrection -> "En cours de correction"
        e.resultatsSaisis == 0L -> "Aucun résultat saisi"
        e.resultatsSaisis == 1L -> "1 résultat saisi"
        else -> "${e.resultatsSaisis} résultats saisis"
    }

    fun resumeNonPubliees(n: EvaluationsNonPubliees): String = when (n.evaluations.size) {
        0 -> "Aucune évaluation en attente de publication depuis plus de ${n.delaiJours} jours."
        1 -> "1 évaluation en attente de publication depuis plus de ${n.delaiJours} jours."
        else -> "${n.evaluations.size} évaluations en attente de publication depuis plus de ${n.delaiJours} jours."
    }
}

// ---------- Appels ----------

suspend fun ApiClient.alertesCours(coursId: String, periodeId: String): AlertesCours =
    get("/eva/v11/cours/${ApiClient.seg(coursId)}/alertes?periode=${ApiClient.q(periodeId)}", AlertesCours.serializer())

suspend fun ApiClient.evaluationsNonPubliees(): EvaluationsNonPubliees =
    get("/eva/v10/non-publiees", EvaluationsNonPubliees.serializer())
